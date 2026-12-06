//! The MCP tools against real runs: the onboarding example's workflow, advanced by a real
//! `queue:work`, read through `spinto:mcp` over stdio and through the HTTP endpoint, and compared
//! with what [`Reader`] returns in process for the same runs.
//!
//! It needs a PostgreSQL database that `migrate` may set up, and the example's binary
//! (`cargo build` at the workspace root). It takes about half a minute, because the workflow really
//! retries, sleeps and waits:
//!
//! ```shell
//! SPINTO_MCP_DATABASE_URL=postgres://127.0.0.1/spinto_mcp_1 \
//!     cargo test --test mcp_runtime -- --ignored --nocapture
//! ```

#![cfg(feature = "mcp")]

mod mcp_support;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Stdio as Piped};
use std::thread;
use std::time::{Duration, Instant};

use laravel::Application;
use mcp_support::{Stdio, example, example_dir, structured, text};
use serde_json::{Value, json};
use spinto::contracts::checks::EXPECTATION_PREFIX;
use spinto::contracts::{RunDetail, TimelineKind};
use spinto::workflows::Reader;

/// The demo puts these in a run's input and in a step's output. No tool may ever show them.
const SECRETS: [&str; 2] = ["tok_live_demo_", "sk_test_demo_"];
const TOKEN: &str = "runtime-test-token-9d27";

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn database_url() -> String {
    std::env::var("SPINTO_MCP_DATABASE_URL")
        .expect("set SPINTO_MCP_DATABASE_URL to a PostgreSQL database this test may migrate")
}

/// Where the runs are, for the example's binary and for the application in this process. The store,
/// the queue and the environment are named too, so no `.env` changes them. Without one, an application
/// is in production, where `migrate` asks first.
fn environment(url: &str) -> [(&str, &str); 5] {
    [
        ("APP_ENV", "local"),
        ("DB_CONNECTION", "postgres"),
        ("DATABASE_URL", url),
        ("WORKFLOW_STORE", "database"),
        ("QUEUE_CONNECTION", "database"),
    ]
}

/// Runs an example command and returns its stdout and stderr together.
fn run(args: &[&str]) -> String {
    let output = example(&environment(&database_url()))
        .args(args)
        .output()
        .expect("the example binary runs");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.status.success(),
        "`{}` failed: {text}",
        args.join(" ")
    );

    text
}

/// `demo:start`, returning the run's ID and its customer's ID.
fn start(failures: u32) -> (String, String) {
    let printed = run(&[
        "demo:start",
        "--failures",
        &failures.to_string(),
        "--pack-seconds",
        "1",
    ]);
    let line = printed
        .lines()
        .find(|line| line.contains("Started run"))
        .unwrap_or_else(|| panic!("no run ID in: {printed}"));
    let words: Vec<&str> = line.split_whitespace().collect();
    let run = words[words.iter().position(|word| *word == "run").expect("run") + 1];
    let customer = words.last().expect("customer").trim_end_matches('.');

    (run.to_owned(), customer.to_owned())
}

/// The runtime's own view of a run, from `workflow:show --json`.
fn show(run: &str) -> Value {
    let printed = example(&environment(&database_url()))
        .args(["workflow:show", run, "--json"])
        .output()
        .expect("workflow:show runs");

    serde_json::from_slice(&printed.stdout).expect("workflow:show prints JSON")
}

fn wait_until(what: &str, timeout: Duration, mut done: impl FnMut() -> bool) {
    let started = Instant::now();

    while !done() {
        assert!(
            started.elapsed() < timeout,
            "timed out after {timeout:?} waiting for {what}"
        );
        thread::sleep(Duration::from_millis(500));
    }
}

/// A finished run, once Spinto has observed the advance that finished it. The worker records that
/// advance just after the store marks the run finished, so a read in between would differ from
/// every later one.
async fn observed_to_the_end(reader: &Reader, run: &str) -> RunDetail {
    let started = Instant::now();
    loop {
        let detail = reader
            .run(run)
            .await
            .expect("the reader reads")
            .expect("the run exists");
        let finished = detail.run.finished_at.as_value().copied();
        let ended = detail.timeline.iter().any(|event| {
            event.kind == TimelineKind::Advanced && finished.is_some_and(|at| event.at >= at)
        });
        if ended {
            return detail;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "timed out waiting for Spinto to observe the advance that finished {run}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

fn waiting_for_approval(run: &str) -> bool {
    show(run)["steps"].as_array().is_some_and(|steps| {
        steps
            .iter()
            .any(|step| step["kind"] == "wait" && step["status"] == "pending")
    })
}

/// Removes the host's expected-behavior checks, which the tools add beside the reader's own
/// evidence, and returns how many there were. The rest must be the reader's record unchanged.
fn without_expectations(run: &mut Value) -> usize {
    let evidence = run["evidence"].as_array_mut().expect("evidence");
    let before = evidence.len();
    evidence.retain(|check| {
        !check["id"]
            .as_str()
            .is_some_and(|id| id.starts_with(EXPECTATION_PREFIX))
    });
    before - evidence.len()
}

/// Removes what differs between two reads of the same records: when each was read, the elapsed time
/// of anything still running, and how the declared behaviors did, which only the tools evaluate.
fn normalized(mut value: Value) -> Value {
    fn strip(value: &mut Value) {
        match value {
            Value::Object(map) => {
                for key in ["readAt", "readStartedAt", "readFinishedAt", "behavior"] {
                    map.remove(key);
                }

                if map.get("durationIsFinal") == Some(&Value::Bool(false)) {
                    map.remove("durationMs");
                }

                map.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }

    strip(&mut value);
    value
}

fn assert_no_secrets(label: &str, text: &str) {
    for secret in SECRETS {
        assert!(!text.contains(secret), "{label} shows `{secret}…`");
    }
}

/// The application in this process, on the same database and workflow store, for the reader's own
/// answer.
fn reader_app() -> Application {
    Application::configure()
        .for_testing(example_dir())
        .with_envs(environment(&database_url()))
        .with_providers(|providers| {
            providers.add(spinto::Spinto::new());
        })
        .create()
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("a free port")
        .local_addr()
        .expect("address")
        .port()
}

/// One JSON-RPC message over HTTP/1.1, the way an MCP client posts it.
fn post(port: u16, token: Option<&str>, message: &Value) -> (u16, String) {
    let body = message.to_string();
    let method = message["method"].as_str().unwrap_or_default();
    let mut request = format!(
        "POST /spinto/mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\nMCP-Protocol-Version: 2026-07-28\r\nMcp-Method: {method}\r\n\
         Connection: close\r\nContent-Length: {}\r\n",
        body.len()
    );

    if let Some(name) = message["params"]["name"].as_str() {
        request.push_str(&format!("Mcp-Name: {name}\r\n"));
    }

    if let Some(token) = token {
        request.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }

    request.push_str("\r\n");
    request.push_str(&body);

    let mut stream =
        TcpStream::connect(("127.0.0.1", port)).expect("the server accepts connections");
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .expect("timeout");
    stream.write_all(request.as_bytes()).expect("send");

    let mut response = String::new();
    stream.read_to_string(&mut response).expect("read");

    let status = response
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("not an HTTP response: {response}"));
    let body = response
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_owned())
        .unwrap_or_default();

    (status, body)
}

fn meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": { "name": "spinto-runtime-test", "version": "0" },
        "io.modelcontextprotocol/clientCapabilities": {},
    })
}

fn tool_call(id: u64, name: &str, arguments: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "tools/call",
        "params": { "name": name, "arguments": arguments, "_meta": meta() },
    })
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL and the example binary; see the module docs"]
async fn the_tools_return_what_the_reader_returns_for_real_runs() {
    let url = database_url();
    run(&["migrate"]);
    let _worker = Process(
        example(&environment(&url))
            .arg("queue:work")
            .stdout(Piped::null())
            .stderr(Piped::null())
            .spawn()
            .expect("queue:work starts"),
    );

    // Approved after one failed provisioning try: completes with a retried step.
    let (approved, approved_customer) = start(1);
    // Left waiting for approval.
    let (waiting, _) = start(0);
    // Rejected: completes on the rejection branch.
    let (rejected, rejected_customer) = start(0);

    for run_id in [&approved, &waiting, &rejected] {
        wait_until("approval wait", Duration::from_secs(60), || {
            waiting_for_approval(run_id)
        });
    }

    run(&["demo:approve", &approved_customer]);
    run(&["demo:approve", &rejected_customer, "--reject"]);

    for run_id in [&approved, &rejected] {
        wait_until("completion", Duration::from_secs(90), || {
            show(run_id)["status"] == "completed"
        });
    }

    // What the reader returns in process for the same runs.
    let app = reader_app();
    let (expected_approved, expected_waiting, expected_rejected, expected_failures) = app
        .scope(async || {
            let reader = Reader::new();
            (
                observed_to_the_end(&reader, &approved).await,
                reader
                    .run(&waiting)
                    .await
                    .expect("the reader reads")
                    .expect("the run exists"),
                observed_to_the_end(&reader, &rejected).await,
                reader
                    .failures(&Default::default())
                    .await
                    .expect("the reader lists failures"),
            )
        })
        .await;

    // stdio, through the legacy handshake, as most clients still start.
    let mut stdio = Stdio::start(&environment(&url));
    stdio.initialize();

    let everything = json!(["entries", "timeline", "graph", "payloads"]);
    let result = stdio.call(
        "inspect_workflow_run",
        json!({ "run_id": approved, "include": everything }),
    );
    assert_eq!(result["isError"], false);
    assert_eq!(structured(&result)["contractVersion"], "spinto.v1");
    assert_eq!(structured(&result)["provenance"]["source"], "workflowStore");

    let mut got = structured(&result)["result"].clone();
    let whole = got.clone();
    assert_eq!(got["omitted"], json!([]));
    got.as_object_mut().expect("a run").remove("omitted");
    assert!(
        without_expectations(&mut got) > 0,
        "the example's expected behaviors were evaluated"
    );
    assert_eq!(
        normalized(got),
        normalized(serde_json::to_value(&expected_approved).expect("serializes")),
        "inspect_workflow_run differs from Reader::run"
    );

    // The runtime agrees on the facts the tools report.
    let runtime = show(&approved);
    assert_eq!(expected_approved.run.status_raw, runtime["status"]);
    let provision = runtime["steps"]
        .as_array()
        .and_then(|steps| {
            steps
                .iter()
                .find(|step| step["name"] == "provision workspace")
        })
        .expect("the runtime recorded provisioning");
    assert_eq!(provision["tries"], 2);

    let result = stdio.call(
        "inspect_workflow_step",
        json!({ "run_id": approved, "entry_id": "step:provision workspace" }),
    );
    assert_eq!(result["isError"], false);
    let entry = &structured(&result)["result"]["entry"];
    assert_eq!(entry["tries"], 2);
    let expected_entry = expected_approved
        .entries
        .iter()
        .find(|entry| entry.id == "step:provision workspace")
        .expect("the reader has the entry");
    assert_eq!(
        normalized(entry.clone()),
        normalized(serde_json::to_value(expected_entry).expect("serializes"))
    );
    // The example's worker runs Spinto's observer, so both tries are observed and listed.
    let answer = text(&result);
    assert!(
        answer.contains("Tries recorded: 2. With Spinto's observations"),
        "{answer}"
    );
    assert!(answer.contains("- try 1 failed (observation)"), "{answer}");
    assert!(
        answer.contains("- try 2 succeeded (observation)"),
        "{answer}"
    );

    let result = stdio.call(
        "inspect_workflow_step",
        json!({ "run_id": approved, "entry_id": "step:no such step" }),
    );
    assert_eq!(result["isError"], true);
    assert_eq!(structured(&result)["error"]["kind"], "notFound");

    // The default answer leaves payloads, the timeline and the graph out, and says so.
    let result = stdio.call("inspect_workflow_run", json!({ "run_id": rejected }));
    let got = &structured(&result)["result"];
    assert_eq!(
        got["omitted"],
        json!(["input", "output", "entries[].output", "timeline", "graph"])
    );
    assert!(got.get("input").is_none());
    assert_eq!(
        got["entries"].as_array().map(Vec::len),
        Some(expected_rejected.entries.len())
    );

    let result = stdio.call(
        "inspect_workflow_run",
        json!({ "run_id": "01000000-0000-7000-8000-000000000000" }),
    );
    assert_eq!(result["isError"], true);
    assert_eq!(structured(&result)["error"]["kind"], "notFound");

    // Lists: the waiting run is on the Waiting page with its token; filters reach the reader.
    let result = stdio.call("list_waiting_workflows", json!({ "limit": 100 }));
    let items = structured(&result)["result"]["page"]["items"].clone();
    let listed = items
        .as_array()
        .and_then(|items| items.iter().find(|run| run["id"] == waiting))
        .expect("the waiting run is listed");
    assert_eq!(
        normalized(listed.clone()),
        normalized(serde_json::to_value(&expected_waiting.run).expect("serializes"))
    );

    let result = stdio.call(
        "list_workflow_runs",
        json!({ "attribute": format!("customer={approved_customer}"), "range": "all" }),
    );
    let ids: Vec<&str> = structured(&result)["result"]["page"]["items"]
        .as_array()
        .expect("a page")
        .iter()
        .filter_map(|run| run["id"].as_str())
        .collect();
    assert_eq!(ids, [approved.as_str()]);

    // The reader's own refusals arrive as tool errors with a kind.
    let result = stdio.call("list_workflow_runs", json!({ "attribute": "customer" }));
    assert_eq!(result["isError"], true);
    assert_eq!(structured(&result)["error"]["kind"], "invalidArgument");

    let result = stdio.call("list_workflow_failures", json!({}));
    let failures = &structured(&result)["result"]["page"];
    assert_eq!(
        failures["items"].as_array().map(Vec::len),
        Some(expected_failures.items.len())
    );

    let result = stdio.call("list_workflow_definitions", json!({}));
    assert!(text(&result).contains("customers.onboard"));

    let result = stdio.call("get_workflow_overview", json!({ "range": "all" }));
    assert_eq!(result["isError"], false);

    let result = stdio.call("get_runtime_capabilities", json!({}));
    assert_eq!(result["isError"], false);
    assert_eq!(structured(&result)["result"]["readOnly"], true);

    // Search finds the retried step's run by entry name, and the runs by attribute value.
    let result = stdio.call(
        "search_workflows",
        json!({ "query": "provision workspace", "limit": 50 }),
    );
    assert!(
        structured(&result)["result"]["matches"]
            .as_array()
            .is_some_and(|matches| matches
                .iter()
                .any(|found| found["run"]["id"] == approved && found["field"] == "entry")),
        "search didn't find the provisioning entry: {}",
        text(&result)
    );

    // Searching for a secret finds nothing: payloads are never searched.
    let result = stdio.call("search_workflows", json!({ "query": "tok_live_demo" }));
    assert_eq!(structured(&result)["result"]["matches"], json!([]));

    // The resource is the same record, declared behaviors included.
    let reply = stdio.request(
        "resources/read",
        json!({ "uri": format!("spinto://runs/{approved}") }),
    );
    let document: Value = serde_json::from_str(
        reply["result"]["contents"][0]["text"]
            .as_str()
            .expect("text"),
    )
    .expect("JSON");
    assert_eq!(
        document["result"]["facts"]["behavior"],
        whole["facts"]["behavior"]
    );
    assert_eq!(normalized(document["result"].clone()), normalized(whole));

    let transcript = stdio.transcript.join("\n");
    assert!(stdio.close().success());
    assert_no_secrets("stdio", &transcript);

    // HTTP, with a real server and the current protocol revision.
    let port = free_port();
    let _server = Process(
        example(&environment(&url))
            .env("SPINTO_MCP_TOKEN", TOKEN)
            .args(["serve", "--port", &port.to_string()])
            .stdout(Piped::null())
            .stderr(Piped::null())
            .spawn()
            .expect("serve starts"),
    );
    wait_until("the server", Duration::from_secs(30), || {
        TcpStream::connect(("127.0.0.1", port)).is_ok()
    });

    let call = tool_call(
        1,
        "inspect_workflow_run",
        json!({ "run_id": approved, "include": everything }),
    );
    let (status, body) = post(port, None, &call);
    assert_eq!(status, 401);
    assert!(!body.contains(&approved));
    assert_eq!(post(port, Some("wrong-token"), &call).0, 401);

    let (status, body) = post(port, Some(TOKEN), &call);
    assert_eq!(status, 200, "{body}");
    assert_no_secrets("HTTP", &body);
    let reply: Value = serde_json::from_str(&body).expect("JSON");
    let mut got = reply["result"]["structuredContent"]["result"].clone();
    got.as_object_mut().expect("a run").remove("omitted");
    assert!(
        without_expectations(&mut got) > 0,
        "the example's expected behaviors were evaluated"
    );
    assert_eq!(
        normalized(got),
        normalized(serde_json::to_value(&expected_approved).expect("serializes")),
        "the HTTP answer differs from Reader::run"
    );

    let mut bodies = vec![body];
    for (id, name, arguments) in [
        (2, "list_workflow_runs", json!({ "limit": 100 })),
        (3, "list_waiting_workflows", json!({})),
        (4, "get_workflow_overview", json!({ "range": "all" })),
        (5, "search_workflows", json!({ "query": "customers" })),
        (
            6,
            "inspect_workflow_step",
            json!({ "run_id": approved, "entry_id": "step:create account" }),
        ),
        (
            7,
            "inspect_workflow_run",
            json!({ "run_id": rejected, "include": everything }),
        ),
    ] {
        let (status, body) = post(port, Some(TOKEN), &tool_call(id, name, arguments));
        assert_eq!(status, 200, "{name}: {body}");
        bodies.push(body);
    }
    assert_no_secrets("HTTP", &bodies.join("\n"));
}
