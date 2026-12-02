//! The HTTP endpoint's guard and protocol handling, in process: no token means no endpoint, every
//! request without the right bearer token gets `401` before anything is read, browser origins the
//! application doesn't serve get `403`, and both protocol eras get answers.

#![cfg(feature = "mcp")]

use laravel::foundation::ApplicationBuilder;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const TOKEN: &str = "mcp-test-token-5b1f0c";

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_URL", "http://localhost"),
            ("WORKFLOW_STORE", "memory"),
        ])
        .with_providers(|providers| {
            providers.add(spinto::Spinto::new());
        })
}

fn with_token() -> Application {
    configure()
        .with_envs([("SPINTO_MCP_TOKEN", TOKEN)])
        .create()
}

fn meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": { "name": "spinto-tests", "version": "0" },
        "io.modelcontextprotocol/clientCapabilities": {},
    })
}

/// A 2026-07-28 request: per-request metadata in `_meta`, mirrored into the required headers.
fn modern(id: u64, method: &str, mut params: Value) -> (Value, Vec<(&'static str, String)>) {
    params["_meta"] = meta();
    let mut headers = vec![
        ("mcp-protocol-version", "2026-07-28".to_owned()),
        ("mcp-method", method.to_owned()),
    ];

    if let Some(name) = params.get("name").and_then(Value::as_str) {
        headers.push(("mcp-name", name.to_owned()));
    }

    (
        json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }),
        headers,
    )
}

async fn post(
    app: &Application,
    body: &Value,
    headers: &[(&str, String)],
    token: Option<&str>,
) -> TestResponse {
    let mut request = app
        .post("/spinto/mcp")
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .body(body.to_string());

    for (name, value) in headers {
        request = request.header(name, value.as_str());
    }

    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }

    request.await
}

#[laravel::test]
async fn without_a_token_there_is_no_endpoint() {
    let app = configure().create();
    let (body, headers) = modern(1, "tools/list", json!({}));

    post(&app, &body, &headers, Some(TOKEN))
        .await
        .assert_not_found();
}

#[laravel::test]
async fn a_request_without_the_bearer_token_is_refused_before_anything_is_read() {
    let app = with_token();
    let (body, headers) = modern(1, "tools/list", json!({}));

    let missing = post(&app, &body, &headers, None).await;
    missing.assert_status(401);
    assert_eq!(missing.header("www-authenticate"), Some("Bearer"));
    assert!(!missing.text().contains("list_workflow_runs"));

    post(&app, &body, &headers, Some("not-the-token"))
        .await
        .assert_status(401);
    post(&app, &body, &headers, Some(&TOKEN[..TOKEN.len() - 1]))
        .await
        .assert_status(401);
    post(&app, &body, &headers, Some(&format!("{TOKEN}x")))
        .await
        .assert_status(401);

    // The scheme must be `Bearer`.
    app.post("/spinto/mcp")
        .header("host", "localhost")
        .header("authorization", format!("Basic {TOKEN}"))
        .header("content-type", "application/json")
        .body(body.to_string())
        .await
        .assert_status(401);
}

/// The answers name runs, entries and errors, so they get the pages' private headers: an answer,
/// a refusal before the token check and a browser origin's `403` alike.
#[laravel::test]
async fn every_answer_carries_the_pages_private_headers() {
    let app = with_token();
    let (body, headers) = modern(3, "tools/list", json!({}));
    let mut foreign = headers.clone();
    foreign.push(("origin", "https://elsewhere.example".to_owned()));

    for (what, response) in [
        ("an answer", post(&app, &body, &headers, Some(TOKEN)).await),
        ("a refusal", post(&app, &body, &headers, None).await),
        (
            "a foreign origin",
            post(&app, &body, &foreign, Some(TOKEN)).await,
        ),
    ] {
        for (name, value) in [
            ("cache-control", "no-store, private"),
            ("referrer-policy", "same-origin"),
            ("x-robots-tag", "noindex, nofollow"),
            ("x-content-type-options", "nosniff"),
            ("x-frame-options", "DENY"),
        ] {
            assert_eq!(response.header(name), Some(value), "{what}: {name}");
        }
        assert!(
            response
                .header("content-security-policy")
                .is_some_and(|policy| policy.contains("frame-ancestors 'none'")),
            "{what}: content-security-policy"
        );
    }
}

#[laravel::test]
async fn the_right_token_lists_the_read_only_tools() {
    let app = with_token();
    let (body, headers) = modern(7, "tools/list", json!({}));

    let response = post(&app, &body, &headers, Some(TOKEN)).await;
    response.assert_ok();
    assert_eq!(response.header("content-type"), Some("application/json"));

    let reply = response.json();
    assert_eq!(reply["id"], 7);
    assert_eq!(reply["result"]["resultType"], "complete");

    let tools = reply["result"]["tools"].as_array().expect("a tool list");
    let names: Vec<&str> = tools
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(
        sorted,
        [
            "get_runtime_capabilities",
            "get_workflow_overview",
            "inspect_batch",
            "inspect_job",
            "inspect_run_attempts",
            "inspect_workflow_run",
            "inspect_workflow_step",
            "list_failed_jobs",
            "list_job_history",
            "list_queue_workers",
            "list_queues",
            "list_waiting_workflows",
            "list_workflow_definitions",
            "list_workflow_failures",
            "list_workflow_runs",
            "search_workflows",
        ]
    );
    assert!(
        names.iter().all(|name| !name.starts_with("spinto_")),
        "clients namespace tools by server name"
    );

    for tool in tools {
        assert_eq!(
            tool["annotations"]["readOnlyHint"], true,
            "{} must be read-only",
            tool["name"]
        );
        assert_eq!(tool["annotations"]["destructiveHint"], false);
        assert_eq!(tool["inputSchema"]["type"], "object");
    }
}

#[laravel::test]
async fn tool_descriptions_say_what_the_runtime_does_not_record() {
    let app = with_token();
    let (body, headers) = modern(1, "tools/list", json!({}));
    let reply = post(&app, &body, &headers, Some(TOKEN)).await.json();
    let description = |name: &str| {
        reply["result"]["tools"]
            .as_array()
            .and_then(|tools| tools.iter().find(|tool| tool["name"] == name))
            .and_then(|tool| tool["description"].as_str())
            .unwrap_or_default()
            .to_owned()
    };

    assert!(description("inspect_workflow_run").contains("running right now has no journal row"));
    assert!(description("inspect_workflow_run").contains("add the tries Spinto observed"));
    assert!(
        description("inspect_workflow_step")
            .contains("earlier tries' errors and times come from Spinto's observations")
    );
    assert!(description("list_workflow_runs").contains("killed worker isn't counted"));
}

#[laravel::test]
async fn a_legacy_client_can_initialize_without_a_session() {
    let app = with_token();
    let initialize = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": { "name": "spinto-tests", "version": "0" },
        },
    });

    let response = post(&app, &initialize, &[], Some(TOKEN)).await;
    response.assert_ok();
    assert_eq!(response.header("mcp-session-id"), None);

    let reply = response.json();
    assert_eq!(reply["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(reply["result"]["serverInfo"]["name"], "spinto");
    assert!(reply["result"]["capabilities"]["tools"].is_object());
    assert!(
        reply["result"]["instructions"]
            .as_str()
            .is_some_and(|text| text.contains("keeps a step's try count and its last error only"))
    );

    let list = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} });
    let reply = post(
        &app,
        &list,
        &[("mcp-protocol-version", "2025-11-25".into())],
        Some(TOKEN),
    )
    .await
    .json();
    assert_eq!(reply["result"]["tools"].as_array().map(Vec::len), Some(16));
}

#[laravel::test]
async fn server_discover_advertises_the_current_revision() {
    let app = with_token();
    let (body, headers) = modern(1, "server/discover", json!({}));
    let reply = post(&app, &body, &headers, Some(TOKEN)).await.json();

    let versions = reply["result"]["supportedVersions"]
        .as_array()
        .expect("versions");
    assert!(versions.contains(&json!("2026-07-28")));
    assert!(versions.contains(&json!("2025-11-25")));
    assert!(reply["result"]["capabilities"]["resources"].is_object());
}

#[laravel::test]
async fn a_tool_call_answers_with_the_contract_version_even_when_the_store_cannot_be_read() {
    let app = with_token();
    let (body, headers) = modern(
        3,
        "tools/call",
        json!({ "name": "list_workflow_runs", "arguments": {} }),
    );
    let reply = post(&app, &body, &headers, Some(TOKEN)).await.json();

    // A tool error the agent can read, not a protocol error.
    assert!(reply.get("error").is_none(), "{reply}");
    assert_eq!(
        reply["result"]["structuredContent"]["contractVersion"],
        "spinto.v1"
    );
    assert_eq!(
        reply["result"]["structuredContent"]["tool"],
        "list_workflow_runs"
    );
    assert_eq!(reply["result"]["isError"], true);

    // The memory store can't list runs, and the message says what still works.
    let error = &reply["result"]["structuredContent"]["error"];
    assert_eq!(error["kind"], "unsupported");
    assert!(
        error["message"]
            .as_str()
            .is_some_and(|message| message.contains("inspect_workflow_run"))
    );
}

#[laravel::test]
async fn unknown_tools_and_unknown_arguments_are_refused() {
    let app = with_token();

    let (body, headers) = modern(
        4,
        "tools/call",
        json!({ "name": "retry_workflow_run", "arguments": {} }),
    );
    let reply = post(&app, &body, &headers, Some(TOKEN)).await.json();
    assert_eq!(reply["error"]["code"], -32602);

    let (body, headers) = modern(
        5,
        "tools/call",
        json!({ "name": "inspect_workflow_run", "arguments": { "run_id": "x", "cancel": true } }),
    );
    let reply = post(&app, &body, &headers, Some(TOKEN)).await.json();
    assert_eq!(reply["result"]["isError"], true);
}

#[laravel::test]
async fn a_browser_origin_the_application_does_not_serve_is_forbidden() {
    let app = with_token();
    let (body, mut headers) = modern(1, "tools/list", json!({}));

    headers.push(("origin", "http://attacker.example".into()));
    post(&app, &body, &headers, Some(TOKEN))
        .await
        .assert_forbidden();

    headers.pop();
    headers.push(("origin", "http://localhost".into()));
    post(&app, &body, &headers, Some(TOKEN)).await.assert_ok();
}

#[laravel::test]
async fn a_host_the_application_does_not_serve_is_forbidden() {
    let app = with_token();
    let (body, headers) = modern(1, "tools/list", json!({}));

    let mut request = app
        .post("/spinto/mcp")
        .header("host", "rebound.example")
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .body(body.to_string());

    for (name, value) in &headers {
        request = request.header(name, value.as_str());
    }

    request.await.assert_forbidden();
}

#[laravel::test]
async fn only_post_is_served() {
    let app = with_token();

    app.get("/spinto/mcp")
        .header("host", "localhost")
        .header("authorization", format!("Bearer {TOKEN}"))
        .await
        .assert_status(405);

    app.get("/spinto/mcp")
        .header("host", "localhost")
        .await
        .assert_status(401);
}

#[laravel::test]
async fn the_endpoint_follows_the_dashboard_path() {
    let app = configure()
        .with_envs([
            ("SPINTO_MCP_TOKEN", TOKEN),
            ("SPINTO_PATH", "/ops/workflows"),
        ])
        .create();
    let (body, headers) = modern(1, "tools/list", json!({}));

    let mut request = app
        .post("/ops/workflows/mcp")
        .header("host", "localhost")
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .body(body.to_string());

    for (name, value) in &headers {
        request = request.header(name, value.as_str());
    }

    request.await.assert_ok();
}
