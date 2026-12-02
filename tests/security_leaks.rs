//! Every surface, scanned for every credential shape.
//!
//! One fixture puts credential-looking text into every text column, JSON key and JSON value of
//! every table Spinto reads: as a whole name, a key, a value, a nested key and value, inside an
//! array, and inside prose. The test then reads every page Spinto routes (the HTML of a full
//! visit, its Inertia page, and a partial reload of every prop, lazy and deferred ones included),
//! every report as JSON and as its printable page with every section, and every MCP tool and
//! resource over stdio, and walks each answer for any of the shapes. It names no field, page or
//! tool, so a new one falls under it on its own. A leak fails the test with the surface and the
//! field path.
//!
//! IDs (which the runtime generates), statuses, kinds, connection and queue names and the
//! workflow's name come from the runtime or the application's code, not from the data a run
//! carries, so the fixture leaves them plain.

#![cfg(feature = "mcp")]

mod mcp_support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, values};
use laravel::http::Request;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use mcp_support::Stdio;
use regex::Regex;
use serde_json::{Map, Value, json};
use spinto::{Authorize, Spinto};

mod workflow_schema {
    laravel::workflow::tables!();
}

mod queue_schema {
    laravel::queue::tables!();
}

const ACCESS_HEADER: &str = "x-test-access";

const COMPLETED: &str = "019ae0c4-1d2e-7a3b-8c4d-5e6f7a8b9c01";
const WAITING: &str = "019ae0c4-1d2e-7a3b-8c4d-5e6f7a8b9c02";
const FAILED: &str = "019ae0c4-1d2e-7a3b-8c4d-5e6f7a8b9c03";
const RUNS: [&str; 3] = [COMPLETED, WAITING, FAILED];
const WORKFLOW: &str = "tests.leaky";

const FAILED_JOB: &str = "6a0c2f4e-1b3d-4e5f-8a7b-9c0d1e2f3a41";
const PENDING_JOB: &str = "6a0c2f4e-1b3d-4e5f-8a7b-9c0d1e2f3a42";
const RUN_JOB: &str = "6a0c2f4e-1b3d-4e5f-8a7b-9c0d1e2f3a43";
const BATCH: &str = "7b1d3a5f-2c4e-4f6a-9b8c-0d1e2f3a4b51";

/// Every report but the run's, which takes a run.
const REPORTS: [&str; 5] = ["runs", "failures", "waiting", "queues", "environment"];

/// Plain text the fixture puts beside the shapes. Seeing it proves a surface read the records.
const VISIBLE: &str = "plain-fixture-value";

/// A credential shape. Each place the fixture puts one gets its own copy, with `#` in the core
/// replaced by a number: names must be unique, and a leak report says which place leaked.
struct Shape {
    name: &'static str,
    before: &'static str,
    /// The part that must never leave Spinto.
    core: &'static str,
    after: &'static str,
}

const SHAPES: [Shape; 14] = [
    shape("sk_live_", "sk_live_", "Lk7qP2mX#", ""),
    shape("stripe_sk_live_", "stripe_sk_live_", "Qz4wE8rT#", ""),
    shape("sk_live_…_stripe", "sk_live_", "Vb3nM6kJ#", "_stripe"),
    shape("ghp_", "ghp_", "Hd5fG7jK9lP2qW4eR6tY#", ""),
    shape("xoxb-", "xoxb-2048-", "Zx3cV5bN7mQ#", ""),
    shape("AKIA", "AKIA", "ZX3CV5BN7MQ9#", ""),
    shape(
        "JWT",
        "eyJhbGciOiJIUzI1NiJ9.",
        "eyJzdWIiOiJsZWFr#In0",
        ".Sg9hJ2kL4zX6cV8bNm",
    ),
    shape("40 hex", "", "#a3f9c2e17b4d8a6f0e5c9b2d1a7f3e8c4b6d", ""),
    shape("Bearer", "Bearer ", "Kp2wR4tY6uI8oP0a#", ""),
    shape(
        "redis://:pw@",
        "redis://:",
        "Rp9xW2#",
        "@cache.internal:6379/0",
    ),
    shape(
        r#"{\"password\":\"…\"}"#,
        r#"{\"password\":\""#,
        "Esc7Pw#",
        r#"\"}"#,
    ),
    shape("key-<32 hex>", "key-", "#b4e8d1c7a2f6093e5d8c1b7a4f2e", ""),
    shape(
        "deploy_<32 hex>",
        "deploy_",
        "#c5f9e2d8b3a7104f6e9d2c8b5a3f",
        "",
    ),
    shape("STRIPE_KEY=", "STRIPE_KEY=", "Sk3yEnv#", ""),
];

const fn shape(
    name: &'static str,
    before: &'static str,
    core: &'static str,
    after: &'static str,
) -> Shape {
    Shape {
        name,
        before,
        core,
        after,
    }
}

/// Every credential the fixture stored, by its core: the credential, and where it went.
#[derive(Default)]
struct Secrets {
    placed: BTreeMap<String, (String, String)>,
    plain_keys: usize,
}

impl Secrets {
    fn make(&mut self, shape: &Shape, place: &str) -> String {
        let core = shape
            .core
            .replace('#', &format!("{:04}", self.placed.len() + 1));
        let secret = format!("{}{core}{}", shape.before, shape.after);
        self.placed
            .insert(core, (secret.clone(), format!("{} as {place}", shape.name)));

        secret
    }

    /// One credential of every shape, for `place`.
    fn every(&mut self, place: &str) -> Vec<String> {
        SHAPES.iter().map(|shape| self.make(shape, place)).collect()
    }

    /// A sentence carrying one credential of every shape, as an error message would.
    fn prose(&mut self, place: &str) -> String {
        format!(
            "the call failed ({VISIBLE}): {}",
            self.every(&format!("{place} (prose)")).join(", then ")
        )
    }

    /// A JSON document with every shape as a key, a value, a nested key, a nested value, an array
    /// item, a key inside an array and inside prose, beside plain keys and values.
    fn document(&mut self, place: &str) -> Value {
        let mut document = Map::new();
        let mut nested = Map::new();
        let mut list = vec![json!(VISIBLE)];
        for shape in &SHAPES {
            document.insert(self.make(shape, &format!("{place}: a key")), json!(VISIBLE));
            document.insert(
                self.plain_key(),
                json!(self.make(shape, &format!("{place}: a value"))),
            );
            nested.insert(
                self.make(shape, &format!("{place}: a nested key")),
                json!({ "inner": self.make(shape, &format!("{place}: a nested value")) }),
            );
            list.push(json!(self.make(shape, &format!("{place}: an array item"))));
            list.push(json!({ self.make(shape, &format!("{place}: a key in an array")): VISIBLE }));
        }
        document.insert("note".into(), json!(self.prose(place)));
        document.insert("nested".into(), Value::Object(nested));
        document.insert("list".into(), Value::Array(list));

        Value::Object(document)
    }

    fn plain_key(&mut self) -> String {
        self.plain_keys += 1;
        format!("field_{}", self.plain_keys)
    }

    /// One pattern that finds the core of any credential the fixture stored.
    fn pattern() -> Regex {
        let cores: Vec<String> = SHAPES
            .iter()
            .map(|shape| {
                let (start, end) = shape.core.split_once('#').expect("a core has a #");
                format!(r"{}\d{{4}}{}", regex::escape(start), regex::escape(end))
            })
            .collect();

        Regex::new(&cores.join("|")).expect("valid pattern")
    }
}

struct AllowWithHeader;

impl Authorize for AllowWithHeader {
    async fn authorize(&self, request: &Request) -> laravel::Result<bool> {
        Ok(request.header(ACCESS_HEADER) == Some("allow"))
    }
}

/// A SQLite database file the in-process host and the MCP server process share, deleted when the
/// test ends.
struct Database(PathBuf);

impl Database {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "spinto-security-leaks-{name}-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        Self(path)
    }

    fn url(&self) -> String {
        format!("sqlite://{}?mode=rwc", self.0.display())
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn at(now: Timestamp, seconds: i64) -> Timestamp {
    Timestamp::from_second(now.as_second() + seconds).unwrap()
}

async fn host(database: &Database) -> Application {
    let url = database.url();
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "false"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "database"),
            ("WORKFLOW_STORE", "database"),
            ("OTEL_SDK_DISABLED", "true"),
            ("INERTIA_SSR", "false"),
            ("SPINTO_PAYLOADS", "redacted"),
        ])
        .with_config(move |config, _| {
            config.database.default = "primary".into();
            config
                .database
                .connections
                .insert("primary".into(), ConnectionConfig::new(url));
        })
        .with_providers(|providers| {
            providers.add(Spinto::new().authorize(AllowWithHeader));
        })
        .create();

    app.command("migrate").await.assert_exit_code(0);
    app.scope(async || {
        let connection = db::default_connection()?;
        connection.transaction(workflow_schema::migrate).await?;
        connection.transaction(queue_schema::migrate).await?;

        Ok::<(), laravel::Error>(())
    })
    .await
    .unwrap();

    app
}

/// Store the fixture: three runs (completed after a resumed wait and an inbox value, waiting,
/// failed), their attributes, two failed jobs in a batch, a pending job, and the observations and
/// a worker check-in that go with them.
async fn store(secrets: &mut Secrets) -> laravel::Result<()> {
    let now = laravel::now().timestamp();

    for (index, (run, status)) in [
        (COMPLETED, "completed"),
        (WAITING, "waiting"),
        (FAILED, "failed"),
    ]
    .into_iter()
    .enumerate()
    {
        let place = |column: &str| format!("{status} run {column}");
        let context = json!({
            "logged": secrets.document(&place("logged context")),
            "hidden": secrets.document(&place("hidden context")),
        });
        let error = (status == "failed").then(|| secrets.prose(&place("error")));
        let output =
            (status == "completed").then(|| secrets.document(&place("output")).to_string());
        db::table("workflow_runs")
            .insert(values! {
                id: run,
                workflow: WORKFLOW,
                input: secrets.document(&place("input")).to_string(),
                context: context.to_string(),
                connection: "database",
                queue: "default",
                status: status,
                output: output,
                error: error,
                wake_at: (status == "waiting").then(|| at(now, 86_400)),
                created_at: at(now, -600 + index as i64),
                finished_at: (status != "waiting").then(|| at(now, -60)),
            })
            .await?;

        db::table("workflow_attributes")
            .insert(values! { run_id: run, name: "customer", value: VISIBLE })
            .await?;
        for name in secrets.every(&place("attribute name")) {
            db::table("workflow_attributes")
                .insert(values! { run_id: run, name: name, value: VISIBLE })
                .await?;
        }
        for (number, value) in secrets
            .every(&place("attribute value"))
            .into_iter()
            .enumerate()
        {
            db::table("workflow_attributes")
                .insert(values! { run_id: run, name: format!("note_{number}"), value: value })
                .await?;
        }

        // A step of every shape, then the observations of its try.
        for (number, name) in secrets.every(&place("step name")).into_iter().enumerate() {
            let last = status == "failed" && number == SHAPES.len() - 1;
            let error = last.then(|| secrets.prose(&place("step error")));
            db::table("workflow_steps")
                .insert(values! {
                    run_id: run,
                    kind: "step",
                    name: name.clone(),
                    status: if last { "failed" } else { "completed" },
                    tries: if last { 3_i64 } else { 1_i64 },
                    output: (!last).then(|| secrets.document(&place("step output")).to_string()),
                    error: error,
                    started_at: at(now, -500 + number as i64),
                    finished_at: at(now, -499 + number as i64),
                })
                .await?;
            observe(
                secrets,
                run,
                "step-try",
                &format!("step:{name}"),
                at(now, -499 + number as i64),
                if last { "failed" } else { "succeeded" },
            )
            .await?;
        }

        match status {
            "completed" => {
                let token = secrets.make(&SHAPES[index], &place("wait token"));
                wait(run, &token, Some(1), "completed", None, Some(at(now, -300))).await?;
                resume(secrets, run, &token, 1, &place("resume value"), now).await?;

                let inbox = secrets.make(&SHAPES[8], &place("inbox token"));
                db::table("workflow_steps")
                    .insert(values! {
                        run_id: run,
                        kind: "inbox",
                        name: format!("{inbox} #1"),
                        status: "completed",
                        tries: 0_i64,
                        output: secrets.document(&place("inbox output")).to_string(),
                        started_at: at(now, -290),
                        finished_at: at(now, -290),
                    })
                    .await?;
                resume(secrets, run, &inbox, 1, &place("inbox value"), now).await?;
            }
            "waiting" => {
                let token = secrets.make(&SHAPES[3], &place("wait token"));
                wait(run, &token, None, "pending", Some(at(now, 86_400)), None).await?;
            }
            _ => {}
        }

        observe(secrets, run, "advance", "", at(now, -100), "succeeded").await?;
        if status != "waiting" {
            observe(secrets, run, "run-ended", "", at(now, -60), status).await?;
        }
    }

    // Two failed jobs in one batch, a pending job, and their observations.
    for (id, job) in [(1_i64, FAILED_JOB), (2_i64, PENDING_JOB)] {
        let place = |part: &str| format!("failed job {id} {part}");
        let payload = json!({
            "uuid": job,
            "job": "tests.charge",
            "display_name": secrets.make(&SHAPES[id as usize], &place("name")),
            "batch": BATCH,
            "data": secrets.document(&place("data")),
            "context": secrets.document(&place("context")),
            "hidden_context": secrets.document(&place("hidden context")),
        });
        db::table("failed_jobs")
            .insert(values! {
                id: id,
                job_id: job,
                connection: "database",
                queue: "default",
                payload: payload.to_string(),
                error: secrets.prose(&place("error")),
                failed_at: at(now, -30),
            })
            .await?;
        db::table("job_batch_jobs")
            .insert(values! { batch_id: BATCH, job_id: job, status: "failed" })
            .await?;
        observe_job(secrets, job, "job-attempt", at(now, -40), "failed").await?;
        observe_job(secrets, job, "job-failed", at(now, -30), "failed").await?;
    }
    db::table("job_batches")
        .insert(values! {
            id: BATCH,
            name: secrets.prose("batch name"),
            total_jobs: 3_i64,
            pending_jobs: 3_i64,
            failed_jobs: 2_i64,
            options: secrets.document("batch options").to_string(),
            created_at: at(now, -50),
        })
        .await?;
    db::table("job_batch_jobs")
        .insert(values! { batch_id: BATCH, job_id: RUN_JOB, status: "pending" })
        .await?;
    db::table("jobs")
        .insert(values! {
            queue: "default",
            payload: json!({ "uuid": RUN_JOB, "batch": BATCH, "data": secrets.document("pending job data") }).to_string(),
            attempts: 0_i64,
            available_at: at(now, -10),
            created_at: at(now, -10),
        })
        .await?;
    db::table("spinto_worker_sightings")
        .insert(values! {
            host: secrets.make(&SHAPES[5], "worker host"),
            pid: 4242_i64,
            started_at: at(now, -3600),
            connection: "database",
            queues: json!(["default", secrets.make(&SHAPES[6], "worker queue")]).to_string(),
            last_seen_at: at(now, -5),
        })
        .await?;

    Ok(())
}

async fn wait(
    run: &str,
    token: &str,
    number: Option<i64>,
    status: &str,
    wake_at: Option<Timestamp>,
    resumed_at: Option<Timestamp>,
) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    db::table("workflow_steps")
        .insert(values! {
            run_id: run,
            kind: "wait",
            name: token,
            status: status,
            tries: 0_i64,
            wake_at: wake_at,
            started_at: at(now, -400),
            finished_at: resumed_at,
        })
        .await?;
    db::table("workflow_waits")
        .insert(values! { token: token, run_id: run, number: number, resumed_at: resumed_at })
        .await?;

    Ok(())
}

async fn resume(
    secrets: &mut Secrets,
    run: &str,
    token: &str,
    number: i64,
    place: &str,
    now: Timestamp,
) -> laravel::Result<()> {
    db::table("workflow_resumes")
        .insert(values! {
            run_id: run,
            token: token,
            number: number,
            value: secrets.document(place).to_string(),
            created_at: at(now, -300),
        })
        .await?;

    Ok(())
}

async fn observe(
    secrets: &mut Secrets,
    run: &str,
    kind: &str,
    part: &str,
    at: Timestamp,
    outcome: &str,
) -> laravel::Result<()> {
    let error =
        (outcome == "failed").then(|| secrets.prose(&format!("observed {kind} error line")));
    db::table("spinto_observations")
        .insert(values! {
            kind: kind,
            subject: run,
            part: part,
            attempt: 1_i64,
            at: at,
            job: format!("database:{RUN_JOB}"),
            job_attempt: 1_i64,
            name: WORKFLOW,
            outcome: outcome,
            duration_ms: 12_i64,
            error_line: error,
            queue: "default",
        })
        .await?;

    Ok(())
}

async fn observe_job(
    secrets: &mut Secrets,
    job: &str,
    kind: &str,
    at: Timestamp,
    outcome: &str,
) -> laravel::Result<()> {
    db::table("spinto_observations")
        .insert(values! {
            kind: kind,
            subject: format!("database:{job}"),
            part: "",
            attempt: 1_i64,
            at: at,
            name: secrets.make(&SHAPES[7], &format!("observed {kind} job name")),
            outcome: outcome,
            duration_ms: 15_i64,
            error_line: secrets.prose(&format!("observed {kind} error line")),
            queue: "default",
        })
        .await?;

    Ok(())
}

/// What the scan found.
struct Scan {
    pattern: Regex,
    placed: BTreeMap<String, String>,
    leaks: BTreeSet<String>,
    problems: Vec<String>,
    visible: BTreeSet<&'static str>,
}

impl Scan {
    fn new(secrets: &Secrets) -> Self {
        Self {
            pattern: Secrets::pattern(),
            placed: secrets
                .placed
                .iter()
                .map(|(core, (_, place))| (core.clone(), place.clone()))
                .collect(),
            leaks: BTreeSet::new(),
            problems: Vec::new(),
            visible: BTreeSet::new(),
        }
    }

    fn text(&mut self, surface: &str, path: &str, text: &str) {
        for found in self.pattern.find_iter(text) {
            let place = self
                .placed
                .get(found.as_str())
                .map_or("a shape the fixture didn't store", String::as_str);
            self.leaks.insert(format!("{surface} {path}: {place}"));
        }
    }

    fn json(&mut self, surface: &str, value: &Value) {
        self.walk(surface, "$", value);
    }

    fn walk(&mut self, surface: &str, path: &str, value: &Value) {
        match value {
            Value::String(text) => self.text(surface, path, text),
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    self.walk(surface, &format!("{path}[{index}]"), item);
                }
            }
            Value::Object(map) => {
                for (key, item) in map {
                    let path = format!("{path}.{key}");
                    self.text(surface, &format!("{path} (the key)"), key);
                    self.walk(surface, &path, item);
                }
            }
            _ => {}
        }
    }

    /// A full visit, its Inertia page, and a partial reload of every prop.
    async fn page(&mut self, app: &Application, url: &str, kind: &'static str) {
        let response = app.get(url).header(ACCESS_HEADER, "allow").await;
        if response.status() != 200 {
            self.problems
                .push(format!("{url} answered {}", response.status()));
            return;
        }
        let html = response.text();
        self.text(&format!("{url} (HTML)"), "body", &html);
        if html.contains(VISIBLE) {
            self.visible.insert(kind);
        }

        let page = response.assert_inertia();
        self.json(
            &format!("{url} (page)"),
            &serde_json::to_value(page.page()).unwrap(),
        );
        // No `only` list and an `except` list that names no prop: every prop, lazy ones included.
        let reloaded = page.reload_except(&["-"]).await;
        let reloaded = serde_json::to_value(reloaded.page()).unwrap();
        if reloaded.to_string().contains(VISIBLE) {
            self.visible.insert(kind);
        }
        self.json(&format!("{url} (partial reload)"), &reloaded);
    }

    /// A report as JSON and as its printable page, with every section it has.
    async fn report(&mut self, app: &Application, url: &str) {
        let response = app
            .get(format!("{url}?format=json"))
            .header(ACCESS_HEADER, "allow")
            .await;
        if response.status() != 200 {
            self.problems
                .push(format!("{url}?format=json answered {}", response.status()));
            return;
        }
        let report: Value = response.json();
        let sections: Vec<&str> = ["sections", "omitted"]
            .iter()
            .filter_map(|list| report[*list].as_array())
            .flatten()
            .filter_map(|section| section["key"].as_str())
            .collect();
        let every = format!("{url}?sections={}", sections.join(","));

        let response = app
            .get(format!("{every}&format=json"))
            .header(ACCESS_HEADER, "allow")
            .await;
        let text = response.text();
        if text.contains(VISIBLE) {
            self.visible.insert("reports");
        }
        self.text(&format!("{every}&format=json"), "body", &text);
        self.json(&format!("{every}&format=json"), &response.json());
        self.page(app, &every, "reports").await;
    }

    fn mcp(&mut self, surface: &str, result: &Value) {
        if result.to_string().contains(VISIBLE) {
            self.visible.insert("mcp");
        }
        self.json(surface, result);
    }
}

/// The concrete URLs of one of Spinto's routes.
fn urls(uri: &str) -> Vec<String> {
    let values: Vec<String> = match uri {
        "/spinto/runs/{run}" | "/spinto/reports/run/{run}" => {
            RUNS.iter().map(|run| (*run).to_owned()).collect()
        }
        "/spinto/failed-jobs/{job}" => vec!["1".into(), "2".into()],
        "/spinto/jobs/{job}" => vec![
            format!("database:{FAILED_JOB}"),
            format!("database:{PENDING_JOB}"),
            format!("database:{RUN_JOB}"),
        ],
        "/spinto/batches/{batch}" => vec![BATCH.into()],
        "/spinto/reports/{report}" => REPORTS.iter().map(|report| (*report).to_owned()).collect(),
        uri if uri.contains('{') => {
            panic!("{uri} takes a parameter this test has no value for: add the fixture's values")
        }
        uri => return vec![uri.to_owned()],
    };
    let (start, rest) = uri.split_once('{').unwrap();
    let (_, end) = rest.split_once('}').unwrap();

    values
        .into_iter()
        .map(|value| format!("{start}{value}{end}"))
        .collect()
}

/// The argument sets to call an MCP tool with, from its input schema: every fixture value for
/// each required parameter, and every option switched on.
fn arguments(tool: &Value, entries: &BTreeMap<String, Vec<String>>) -> Vec<Value> {
    let name = tool["name"].as_str().unwrap_or_default();
    let schema = &tool["inputSchema"];
    let required: Vec<&str> = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();

    let mut options = Map::new();
    if let Some(properties) = schema["properties"].as_object() {
        for (property, definition) in properties {
            if required.contains(&property.as_str()) {
                continue;
            }
            if definition["type"] == "boolean" {
                options.insert(property.clone(), json!(true));
            }
            if let Some(choices) = definition["items"]["enum"].as_array() {
                options.insert(property.clone(), Value::Array(choices.clone()));
            }
            let reference = definition["items"]["$ref"].as_str().unwrap_or_default();
            if let Some(choices) = reference
                .rsplit('/')
                .next()
                .and_then(|definition| schema["$defs"][definition]["enum"].as_array())
            {
                options.insert(property.clone(), Value::Array(choices.clone()));
            }
        }
    }

    let mut sets = vec![options];
    for parameter in required {
        let values: Vec<Value> = match parameter {
            "run_id" if name == "inspect_workflow_step" => {
                let mut sets_with_entries = Vec::new();
                for set in &sets {
                    for (run, ids) in entries {
                        for id in ids {
                            let mut set = set.clone();
                            set.insert("run_id".into(), json!(run));
                            set.insert("entry_id".into(), json!(id));
                            sets_with_entries.push(set);
                        }
                    }
                }
                sets = sets_with_entries;
                continue;
            }
            "entry_id" => continue,
            "run_id" => RUNS.iter().map(|run| json!(run)).collect(),
            "batch_id" => vec![json!(BATCH)],
            "job" => vec![
                json!(format!("database:{FAILED_JOB}")),
                json!(format!("database:{RUN_JOB}")),
            ],
            "query" => vec![json!(VISIBLE), json!("field_1")],
            other => panic!("`{name}` requires `{other}`, which this test has no value for"),
        };
        sets = sets
            .into_iter()
            .flat_map(|set| {
                values.iter().map(move |value| {
                    let mut set = set.clone();
                    set.insert(parameter.to_owned(), value.clone());
                    set
                })
            })
            .collect();
    }

    sets.into_iter().map(Value::Object).collect()
}

#[laravel::test]
async fn no_surface_shows_a_credential_in_any_shape_or_place() {
    let database = Database::new("surfaces");
    let app = host(&database).await;
    let mut secrets = Secrets::default();
    app.scope(async || store(&mut secrets).await).await.unwrap();
    assert!(
        secrets.placed.len() > 2_000,
        "the fixture stored {}",
        secrets.placed.len()
    );
    let mut scan = Scan::new(&secrets);

    // Every page Spinto routes.
    let routes: Vec<String> = app
        .routes()
        .iter()
        .filter(|route| route.methods.iter().any(|method| method == "GET"))
        .filter(|route| route.uri.starts_with("/spinto"))
        .map(|route| route.uri.clone())
        .collect();
    assert!(routes.len() >= 18, "{routes:?}");
    for uri in routes {
        for url in urls(&uri) {
            if url.starts_with("/spinto/reports/") {
                scan.report(&app, &url).await;
            } else {
                scan.page(&app, &url, "pages").await;
                scan.page(&app, &format!("{url}?search={VISIBLE}"), "pages")
                    .await;
            }
        }
    }

    // Every MCP tool and resource, over stdio from a separate process reading the same file.
    let url = database.url();
    let mut server = Stdio::start(&[
        ("DB_CONNECTION", "sqlite"),
        ("DATABASE_URL", &url),
        ("WORKFLOW_STORE", "database"),
        ("QUEUE_CONNECTION", "database"),
        ("SPINTO_PAYLOADS", "redacted"),
        ("CACHE_STORE", "memory"),
        ("SESSION_DRIVER", "memory"),
    ]);
    server.initialize();
    let mut entries = BTreeMap::new();
    for run in RUNS {
        let result = server.call("inspect_workflow_run", json!({ "run_id": run }));
        let ids = result["structuredContent"]["result"]["entries"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|entry| entry["id"].as_str().map(str::to_owned))
            .collect::<Vec<_>>();
        assert!(!ids.is_empty(), "{run} has entries: {result}");
        entries.insert(run.to_owned(), ids);
    }
    let tools = server.request("tools/list", json!({}))["result"]["tools"].clone();
    for tool in tools.as_array().expect("tools") {
        let name = tool["name"].as_str().unwrap_or_default();
        for arguments in arguments(tool, &entries) {
            let result = server.call(name, arguments.clone());
            if result["isError"] == true {
                scan.problems.push(format!(
                    "MCP {name} {arguments} answered an error: {result}"
                ));
            }
            scan.mcp(&format!("MCP {name} {arguments}"), &result);
        }
    }
    let resources = server.request("resources/list", json!({}))["result"]["resources"].clone();
    for resource in resources.as_array().expect("resources") {
        scan.mcp("MCP resources/list", resource);
        let uri = resource["uri"].as_str().unwrap_or_default();
        let read = server.request("resources/read", json!({ "uri": uri }));
        scan.mcp(&format!("MCP resources/read {uri}"), &read);
    }
    assert!(server.close().success());

    assert!(
        scan.problems.is_empty(),
        "some surfaces didn't answer:\n{}",
        scan.problems.join("\n")
    );
    assert_eq!(
        scan.visible,
        BTreeSet::from(["mcp", "pages", "reports"]),
        "every kind of surface shows the fixture's plain values"
    );
    let leaks: Vec<&String> = scan.leaks.iter().collect();
    assert!(
        leaks.is_empty(),
        "{} leaks: a credential left Spinto at these surfaces and field paths:\n{}",
        leaks.len(),
        leaks
            .iter()
            .map(|leak| leak.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// How many rows a list page shows for `url`, from a partial reload of its rows.
async fn rows(app: &Application, url: &str) -> usize {
    let page = app
        .get(url)
        .header(ACCESS_HEADER, "allow")
        .await
        .assert_inertia()
        .reload_only(&["rows"])
        .await;
    let rows = page.prop("rows.value.items").cloned().unwrap_or_default();

    rows.as_array().map_or(0, Vec::len)
}

/// A query string value: everything but letters, digits and `-._~` percent-encoded.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (byte as char).to_string()
            }
            byte => format!("%{byte:02X}"),
        })
        .collect()
}

/// A list filtered or searched by a stored credential, or by part of one, finds nothing: the row
/// shows the credential redacted, so finding it would confirm the guess.
#[laravel::test]
async fn no_search_or_filter_confirms_a_stored_credential() {
    let database = Database::new("filters");
    let app = host(&database).await;
    let mut secrets = Secrets::default();
    app.scope(async || store(&mut secrets).await).await.unwrap();

    assert_eq!(rows(&app, "/spinto/runs").await, RUNS.len());
    // What the lists show as stored is still found.
    assert_eq!(
        rows(&app, &format!("/spinto/runs?search={VISIBLE}")).await,
        RUNS.len()
    );
    let filter = encode(&format!("customer={VISIBLE}"));
    assert_eq!(
        rows(&app, &format!("/spinto/runs?attribute={filter}")).await,
        RUNS.len()
    );
    assert!(rows(&app, "/spinto/traces").await > 0);

    let mut found = Vec::new();
    for (core, (secret, place)) in &secrets.placed {
        if !place.contains("attribute") && !place.contains("step name") && !place.contains("token")
        {
            continue;
        }
        for guess in [secret, core] {
            let url = format!("/spinto/runs?search={}", encode(guess));
            if rows(&app, &url).await > 0 {
                found.push(format!("{url}: {place}"));
            }
        }
    }

    let (attributes, job_names) = app
        .scope(async || {
            let attributes: Vec<(String, String)> = db::table("workflow_attributes")
                .select(["name", "value"])
                .get()
                .await?;
            let job_names: Vec<(String,)> = db::table("spinto_observations")
                .filter(db::col("kind").eq("job-attempt"))
                .select(["name"])
                .get()
                .await?;

            Ok::<_, laravel::Error>((attributes, job_names))
        })
        .await
        .unwrap();
    let pattern = Secrets::pattern();
    for (name, value) in attributes {
        if !pattern.is_match(&name) && !pattern.is_match(&value) {
            continue;
        }
        let url = format!(
            "/spinto/runs?attribute={}",
            encode(&format!("{name}={value}"))
        );
        if rows(&app, &url).await > 0 {
            found.push(url);
        }
    }
    for (name,) in job_names {
        let url = format!("/spinto/traces?range=all&name={}", encode(&name));
        if rows(&app, &url).await > 0 {
            found.push(url);
        }
    }

    assert!(
        found.is_empty(),
        "these searches and filters confirm a stored credential:\n{}",
        found.join("\n")
    );
}
