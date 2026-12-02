//! Adversarial redaction and escaping checks: a run full of secrets, read back through every surface
//! Spinto has. No secret may appear in any of them, and markup in run data must stay text.
//!
//! The fixture test proves the secrets really are in the store, so the other tests can't pass by
//! reading nothing.

use app::models::User;
use laravel::context;
use laravel::db::{self, col};
use laravel::queue::Queueable;
use laravel::testing::prelude::*;
use laravel::workflow::{self, Run, RunId, workflow};
use serde_json::{Value, json};
use spinto::contracts::{Known, RunDetail, RunFilters};
use spinto::workflows::Reader;
use spinto::workflows::redaction::REDACTED;

const BILLING_TOKEN: &str = "tok_live_demo_000042_secret";
const API_KEY: &str = "sk_test_demo_000042_do_not_show";
/// An attribute name and a JSON key that look like credentials: the names themselves are secret.
const SECRET_ATTRIBUTE_NAME: &str = "sk_test_demo_attrname_000042";
const SECRET_PAYLOAD_KEY: &str = "sk_test_demo_payloadkey_000042";
/// A JWT whose header, claims and signature are all distinctive.
const JWT: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiJvcHNAc3BpbnRvLnRlc3QiLCJyb2xlIjoiYWRtaW4ifQ.c3BpbnRvLWZpeHR1cmUtc2lnbmF0dXJl";
const WEBHOOK: &str = "https://deploy:hunter2-fixture-password@hooks.example.com/notify";
const HIDDEN_CONTEXT_KEY: &str = "hidden_billing_marker";
const HIDDEN_CONTEXT_VALUE: &str = "hidden-context-value-7f3a";
const LOGGED_CONTEXT_SECRET: &str = "sk_test_demo_logged_context_9c1e";

/// Substrings that must never leave the server. Each is distinctive enough that JSON or HTML
/// escaping can't hide it.
const SECRETS: &[&str] = &[
    "tok_live_demo_",
    "sk_test_demo_",
    "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9",
    "eyJzdWIiOiJvcHNAc3BpbnRvLnRlc3QiLCJyb2xlIjoiYWRtaW4ifQ",
    "c3BpbnRvLWZpeHR1cmUtc2lnbmF0dXJl",
    "hunter2-fixture-password",
    HIDDEN_CONTEXT_KEY,
    HIDDEN_CONTEXT_VALUE,
];

/// Benign values that must still be shown, so a page that shows nothing can't pass.
const VISIBLE: &str = "visible-benign-marker";
const VISIBLE_OUTPUT: &str = "acct_visible_000042";
const ERROR_TEXT: &str = "answered 401";

/// Markup that must render as text.
const MARKUP: &str = r#"</script><script>alert("spinto-xss")</script>"><img src=x onerror=alert("spinto-xss")>"#;
const RAW_MARKUP: &[&str] = &[r#"<script>alert("spinto-xss")"#, "<img src=x onerror"];

#[derive(Queueable)]
pub struct LeakyCheckout {
    pub customer_id: i64,
    pub billing_token: String,
    pub profile: Value,
    pub webhook: String,
    pub note: String,
    pub marker: String,
}

#[workflow(name = "security.leaky-checkout")]
impl LeakyCheckout {
    async fn handle(self, run: &Run) -> laravel::Result<()> {
        run.step("issue api key", async {
            Ok(json!({
                "api_key": API_KEY,
                "public_id": VISIBLE_OUTPUT,
                "grants": [{ "refresh_token": JWT }, { "kind": "plain" }],
                "session": { "id": "s-1", "user": "ada" },
                "headers": ["Accept: application/json", format!("Authorization: Bearer {JWT}")],
            }))
        })
        .await?;

        run.set_attribute("callback", WEBHOOK);
        run.set_attribute("last_header", format!("Bearer {JWT}"));

        run.step("call webhook", async {
            Err::<(), _>(laravel::Error::msg(format!(
                "POST {WEBHOOK} {ERROR_TEXT} for Authorization: Bearer {JWT} (api_key={API_KEY}, billing_token={BILLING_TOKEN})"
            )))
        })
        .tries(1)
        .await?;

        Ok(())
    }
}

fn with_the_database_store() -> Application {
    app::testing::configure()
        .with_env("WORKFLOW_STORE", "database")
        .create()
}

/// Starts the run on the sync queue, so it has failed by the time this returns.
async fn leaky_run() -> laravel::Result<RunId> {
    context::add("api_key", LOGGED_CONTEXT_SECRET);
    context::add_hidden(HIDDEN_CONTEXT_KEY, HIDDEN_CONTEXT_VALUE);

    let run = LeakyCheckout {
        customer_id: 42,
        billing_token: BILLING_TOKEN.to_owned(),
        profile: json!({
            "customer": {
                "name": "Ada",
                "contacts": [
                    { "email": "ada@example.com", "api_key": API_KEY },
                    { "password": "hunter2-fixture-password" },
                ],
                "credentials": { "username": "ada", "pin": "4921" },
                "headers": { "Authorization": format!("Bearer {JWT}") },
                SECRET_PAYLOAD_KEY: "plain",
            },
            "webhooks": [WEBHOOK],
        }),
        webhook: WEBHOOK.to_owned(),
        note: MARKUP.to_owned(),
        marker: VISIBLE.to_owned(),
    }
    .start()
    .attribute("customer", "42")
    .attribute("token", BILLING_TOKEN)
    .attribute("auth", format!("Bearer {JWT}"))
    .attribute(SECRET_ATTRIBUTE_NAME, "x")
    .await?;

    context::forget("api_key");
    context::forget_hidden(HIDDEN_CONTEXT_KEY);

    Ok(run)
}

fn assert_no_secrets(surface: &str, body: &str) {
    for secret in SECRETS {
        assert!(!body.contains(secret), "{surface} shows `{secret}`");
    }
    assert!(
        !body.contains(LOGGED_CONTEXT_SECRET),
        "{surface} shows a logged context value"
    );
}

fn assert_markup_is_text(surface: &str, body: &str) {
    for raw in RAW_MARKUP {
        assert!(!body.contains(raw), "{surface} has live markup `{raw}`");
    }
}

#[laravel::test(app = with_the_database_store)]
async fn the_fixture_puts_every_secret_in_the_store(_app: Application) -> laravel::Result<()> {
    let run = leaky_run().await?;
    let info = workflow::find(run).await?.expect("the run is in the store");
    assert_eq!(info.status(), laravel::workflow::Status::Failed);

    let id = run.to_string();
    let (input, context, error): (String, String, Option<String>) = db::table("workflow_runs")
        .filter(col("id").eq(id.as_str()))
        .select(["input", "context", "error"])
        .first()
        .await?
        .expect("the run row exists");
    let outputs: Vec<Option<String>> = db::table("workflow_steps")
        .filter(col("run_id").eq(id.as_str()))
        .pluck("output")
        .await?;
    let attributes: Vec<(String, String)> = db::table("workflow_attributes")
        .filter(col("run_id").eq(id.as_str()))
        .select(["name", "value"])
        .get()
        .await?;
    let attributes: Vec<String> = attributes
        .into_iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    let stored = [
        input,
        context,
        error.unwrap_or_default(),
        outputs.into_iter().flatten().collect(),
        attributes.join(" "),
    ]
    .join("\n");

    for secret in [
        BILLING_TOKEN,
        API_KEY,
        JWT,
        "hunter2-fixture-password",
        LOGGED_CONTEXT_SECRET,
        SECRET_ATTRIBUTE_NAME,
        SECRET_PAYLOAD_KEY,
    ] {
        assert!(
            stored.contains(secret),
            "the fixture didn't store `{secret}`, so the surface tests would prove nothing"
        );
    }

    Ok(())
}

#[laravel::test(app = with_the_database_store)]
async fn the_reader_never_returns_a_secret(_app: Application) -> laravel::Result<()> {
    let run = leaky_run().await?;
    let id = run.to_string();
    let reader = Reader::new();

    let detail = reader.run(&id).await?.expect("the reader finds the run");
    let json = serde_json::to_string(&detail).expect("the detail serializes");
    assert_no_secrets("Reader::run", &json);
    assert!(json.contains(VISIBLE), "Reader::run hides benign input");
    assert!(json.contains(VISIBLE_OUTPUT), "Reader::run hides benign step output");

    for (surface, list) in [
        (
            "Reader::runs",
            serde_json::to_string(&reader.runs(&RunFilters::default()).await?),
        ),
        (
            "Reader::failures",
            serde_json::to_string(&reader.failures(&RunFilters::default()).await?),
        ),
        (
            "Reader::overview",
            serde_json::to_string(&reader.overview("24h").await?),
        ),
    ] {
        let list = list.expect("the list serializes");
        assert_no_secrets(surface, &list);
        assert!(
            list.contains(&id),
            "{surface} doesn't show the run, so it proves nothing"
        );
    }

    Ok(())
}

#[laravel::test(app = with_the_database_store)]
async fn the_reader_redacts_each_place_a_run_holds_secrets(_app: Application) -> laravel::Result<()> {
    let run = leaky_run().await?;
    let detail: RunDetail = Reader::new()
        .run(&run.to_string())
        .await?
        .expect("the reader finds the run");

    let Known::Value { value: input } = &detail.input else {
        panic!("the input should be shown redacted, not {:?}", detail.input);
    };
    assert_eq!(
        input.json["billing_token"], REDACTED,
        "a secret key's value is replaced"
    );
    assert_eq!(
        input.json["profile"]["customer"]["contacts"][0]["api_key"], REDACTED,
        "nested in an array"
    );
    assert_eq!(input.json["profile"]["customer"]["contacts"][1]["password"], REDACTED);
    assert_eq!(input.json["profile"]["customer"]["headers"]["Authorization"], REDACTED);
    assert_eq!(
        input.json["profile"]["customer"]["name"], "Ada",
        "a benign nested value stays"
    );
    assert_eq!(
        input.json["profile"]["customer"]["contacts"][0]["email"], "ada@example.com",
        "emails stay"
    );
    assert_eq!(
        input.json["profile"]["customer"]["credentials"], REDACTED,
        "a secret key hides its whole object"
    );
    assert_eq!(input.json["marker"], VISIBLE);
    for path in ["/billing_token", "/profile/customer/contacts/0/api_key"] {
        assert!(
            input.redacted_paths.iter().any(|redacted| redacted == path),
            "`{path}` isn't listed as redacted"
        );
    }

    let webhook = input.json["webhook"].as_str().expect("the webhook is a string");
    assert!(
        webhook.contains("hooks.example.com") && !webhook.contains("hunter2"),
        "a URL keeps everything but its password: {webhook}"
    );

    let attribute = |name: &str| detail.run.attributes.get(name).cloned().unwrap_or_default();
    assert_eq!(attribute("customer"), "42", "a benign attribute stays");
    assert_eq!(
        attribute("token"),
        REDACTED,
        "an attribute named like a secret is hidden"
    );
    assert_eq!(attribute("auth"), REDACTED, "`auth` is a whole word of the name");
    assert!(
        !attribute("callback").contains("hunter2"),
        "an attribute's URL password is hidden"
    );
    assert!(
        !attribute("last_header").contains("eyJ"),
        "an attribute's bearer token is hidden"
    );

    let Known::Value { value: error } = &detail.error else {
        panic!("the run's error should be shown redacted, not {:?}", detail.error);
    };
    assert!(
        error.message.contains(ERROR_TEXT),
        "the error text is kept, not dropped: {}",
        error.message
    );
    assert_no_secrets("the run's error", &error.message);

    let step = detail
        .entries
        .iter()
        .find(|entry| entry.name == "call webhook")
        .expect("the failed step is shown");
    let Known::Value { value: step_error } = &step.error else {
        panic!("the step's error should be shown redacted, not {:?}", step.error);
    };
    assert!(step_error.message.contains(ERROR_TEXT));
    assert_no_secrets("the step's error", &step_error.message);

    let issued = detail
        .entries
        .iter()
        .find(|entry| entry.name == "issue api key")
        .expect("the step is shown");
    let Known::Value { value: output } = &issued.output else {
        panic!("the step's output should be shown redacted, not {:?}", issued.output);
    };
    assert_eq!(output.json["public_id"], VISIBLE_OUTPUT);
    assert_eq!(output.json["api_key"], REDACTED);
    assert_eq!(
        output.json["grants"][0]["refresh_token"], REDACTED,
        "nested in an array"
    );
    assert_eq!(output.json["grants"][1]["kind"], "plain");
    assert_eq!(output.json["session"], REDACTED, "`session` is a whole word of the key");
    let headers = output.json["headers"].to_string();
    assert!(
        headers.contains("Accept: application/json") && !headers.contains("eyJ"),
        "a bearer header string is cut, not dropped: {headers}"
    );
    assert_no_secrets("the step's output", &output.json.to_string());

    let Known::Value { value: keys } = &detail.context_keys else {
        panic!("the context keys should be shown, not {:?}", detail.context_keys);
    };
    assert!(
        keys.iter().any(|key| key == "api_key"),
        "a logged context value is named: {keys:?}"
    );
    assert!(
        !keys.iter().any(|key| key == HIDDEN_CONTEXT_KEY),
        "a hidden context value is never named"
    );

    Ok(())
}

#[laravel::test(app = with_the_database_store)]
async fn the_reader_keeps_markup_as_data(_app: Application) -> laravel::Result<()> {
    let run = leaky_run().await?;
    let detail = Reader::new()
        .run(&run.to_string())
        .await?
        .expect("the reader finds the run");
    let Known::Value { value: input } = &detail.input else {
        panic!("the input should be shown, not {:?}", detail.input);
    };

    assert_eq!(
        input.json["note"], MARKUP,
        "markup reaches the page as a plain string, neither run nor mangled"
    );

    Ok(())
}

#[laravel::test(app = with_the_database_store)]
async fn no_page_shows_a_secret(app: Application) -> laravel::Result<()> {
    let operator = User::factory().operator().create().await?;
    let run = leaky_run().await?;
    let detail = format!("/spinto/runs/{run}");

    let html = app.get(&detail).acting_as(&operator).await;
    html.assert_ok();
    let body = html.text();
    assert_no_secrets("the run page's HTML", &body);
    assert_markup_is_text("the run page's HTML", &body);
    assert!(
        body.contains(&run.to_string()) && body.contains(VISIBLE),
        "the run page's HTML shows no run data"
    );

    let visit = app
        .get(&detail)
        .acting_as(&operator)
        .header("x-inertia", "true")
        .header("x-requested-with", "XMLHttpRequest")
        .await;
    visit.assert_ok();
    let page: Value = serde_json::from_str(&visit.text()).expect("an Inertia visit answers with JSON");
    assert_no_secrets("the run page's Inertia JSON", &page.to_string());
    assert!(
        holds_string(&page, MARKUP),
        "markup in run data should reach the page as text, unchanged"
    );

    let props: Vec<String> = page["props"]
        .as_object()
        .expect("the page has props")
        .keys()
        .cloned()
        .collect();
    for prop in &props {
        let reload = visit.assert_inertia().reload_only(&[prop.as_str()]).await;
        let reloaded = serde_json::to_string(reload.page()).expect("the page serializes");
        assert_no_secrets(&format!("a partial reload of `{prop}`"), &reloaded);
    }

    for list in [
        "/spinto",
        "/spinto/runs",
        "/spinto/runs?status=failed",
        "/spinto/failures",
        "/spinto/waiting",
        "/spinto/workflows",
    ] {
        let page = app.get(list).acting_as(&operator).await;
        page.assert_ok();
        assert_no_secrets(list, &page.text());
        assert_markup_is_text(list, &page.text());
    }

    Ok(())
}

const MCP_TOKEN: &str = "security-redaction-mcp-token-8d41";

fn with_the_database_store_and_mcp() -> Application {
    app::testing::configure()
        .with_env("WORKFLOW_STORE", "database")
        .with_env("SPINTO_MCP_TOKEN", MCP_TOKEN)
        .create()
}

/// Calls one MCP tool over Spinto's HTTP endpoint and returns the JSON-RPC reply.
async fn call_tool(app: &Application, name: &str, arguments: Value, token: Option<&str>) -> (u16, String) {
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": name,
            "arguments": arguments,
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientInfo": { "name": "security-tests", "version": "0" },
                "io.modelcontextprotocol/clientCapabilities": {},
            },
        },
    });
    let mut request = app
        .post("/spinto/mcp")
        .header("host", "localhost")
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .header("mcp-protocol-version", "2026-07-28")
        .header("mcp-method", "tools/call")
        .header("mcp-name", name)
        .body(body.to_string());
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = request.await;
    (response.status().as_u16(), response.text())
}

/// Every MCP tool that returns runs, entries, errors or lists, called for `leaky_run()`, returns
/// no fixture secret and no live markup, and a request without the token is refused before any read.
#[laravel::test(app = with_the_database_store_and_mcp)]
async fn mcp_never_returns_a_secret(app: Application) -> laravel::Result<()> {
    let run = leaky_run().await?.to_string();

    let (status, body) = call_tool(&app, "list_workflow_runs", json!({}), None).await;
    assert_eq!(status, 401, "a request without the token is refused: {body}");
    assert_no_secrets("the refused MCP request", &body);

    let (status, body) = call_tool(
        &app,
        "inspect_workflow_run",
        json!({ "run_id": run, "include": ["entries", "timeline", "graph", "payloads"] }),
        Some(MCP_TOKEN),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_no_secrets("inspect_workflow_run", &body);
    assert!(body.contains(&run), "inspect_workflow_run returned the run: {body}");

    let reply: Value = serde_json::from_str(&body).expect("the MCP reply is JSON");
    let entries: Vec<String> = reply["result"]["structuredContent"]["result"]["entries"]
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| entry["id"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    assert!(!entries.is_empty(), "the leaky run has entries to inspect: {body}");
    for entry in &entries {
        let (status, body) = call_tool(
            &app,
            "inspect_workflow_step",
            json!({ "run_id": run, "entry_id": entry }),
            Some(MCP_TOKEN),
        )
        .await;
        assert_eq!(status, 200, "{body}");
        assert_no_secrets(&format!("inspect_workflow_step {entry}"), &body);
    }

    for (tool, arguments) in [
        ("list_workflow_runs", json!({})),
        ("list_workflow_failures", json!({})),
        ("list_waiting_workflows", json!({})),
        ("list_workflow_definitions", json!({})),
        ("get_workflow_overview", json!({ "range": "all" })),
        ("get_runtime_capabilities", json!({})),
        ("search_workflows", json!({ "query": "checkout" })),
        ("search_workflows", json!({ "query": "tok_live" })),
    ] {
        let (status, body) = call_tool(&app, tool, arguments, Some(MCP_TOKEN)).await;
        assert_eq!(status, 200, "{tool}: {body}");
        assert_no_secrets(tool, &body);
    }

    Ok(())
}

/// A wait token that looks like a provider key. The run also has a step named after it, so two
/// different names need replacing in one run.
const SECRET_WAIT: &str = "sk_live_waitname_000042";

#[derive(Queueable)]
pub struct SecretWait {
    pub token: String,
}

#[workflow(name = "security.secret-wait")]
impl SecretWait {
    async fn handle(self, run: &Run) -> laravel::Result<()> {
        run.step(format!("charge {}", self.token), async {
            Ok(json!({ "charged": true }))
        })
        .await?;
        run.wait_for::<bool>(self.token.as_str()).await?;

        Ok(())
    }
}

/// Starts the run on the sync queue, so it waits for `SECRET_WAIT` by the time this returns.
async fn secret_wait_run() -> laravel::Result<String> {
    let run = SecretWait {
        token: SECRET_WAIT.to_owned(),
    }
    .start()
    .await?;
    let info = workflow::find(run).await?.expect("the run is in the store");
    assert!(
        info.steps().iter().any(|step| step.name() == SECRET_WAIT),
        "the fixture didn't store the wait token, so the surface tests would prove nothing"
    );

    Ok(run.to_string())
}

/// A list page's rows, which load in a partial reload after the page itself.
async fn rows(app: &Application, operator: &User, url: &str) -> String {
    let visit = app
        .get(url)
        .acting_as(operator)
        .header("x-inertia", "true")
        .header("x-requested-with", "XMLHttpRequest")
        .await;
    visit.assert_ok();
    let reload = visit.assert_inertia().reload_only(&["rows"]).await;

    serde_json::to_string(reload.page()).expect("the page serializes")
}

fn assert_no_secret_wait(surface: &str, body: &str) {
    assert!(!body.contains("sk_live_waitname"), "{surface} shows the wait token");
    assert!(
        body.contains("[redacted 1]") && body.contains("[redacted 2]"),
        "{surface} doesn't show the replaced names, so it proves nothing: {body}"
    );
}

/// C10, R2: a wait token or entry name that looks like a credential is replaced wherever a page or
/// tool shows it, entry IDs included, and the run says which names were replaced and why.
#[laravel::test(app = with_the_database_store_and_mcp)]
async fn a_credential_wait_name_never_leaves_the_server(app: Application) -> laravel::Result<()> {
    let operator = User::factory().operator().create().await?;
    let run = secret_wait_run().await?;

    let detail = Reader::new().run(&run).await?.expect("the reader finds the run");
    let ids: Vec<&str> = detail.entries.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(
        ids,
        ["step:[redacted 1]", "wait:[redacted 2]"],
        "each replaced name keeps its own ID"
    );
    assert_eq!(detail.run.waiting_for, ["[redacted 2]"]);
    let replaced = detail
        .evidence
        .iter()
        .find(|check| check.id == "redacted-names")
        .expect("the run says which names were replaced");
    assert!(
        replaced.detail.contains("workflow_steps.name") && replaced.detail.contains("workflow_waits.token"),
        "the check names the replaced paths: {}",
        replaced.detail
    );
    assert_no_secret_wait("Reader::run", &serde_json::to_string(&detail).expect("serializes"));

    let page = app
        .get(format!("/spinto/runs/{run}"))
        .acting_as(&operator)
        .header("x-inertia", "true")
        .header("x-requested-with", "XMLHttpRequest")
        .await;
    page.assert_ok();
    assert_no_secret_wait("the run page's props", &page.text());

    for list in ["/spinto/waiting", "/spinto/runs"] {
        let body = rows(&app, &operator, list).await;
        assert!(body.contains(&run), "{list} doesn't list the run");
        assert!(!body.contains("sk_live_waitname"), "{list} shows the wait token");
        assert!(
            body.contains("[redacted 2]"),
            "{list} doesn't show what the run waits for"
        );
    }

    let (status, body) = call_tool(&app, "list_waiting_workflows", json!({}), Some(MCP_TOKEN)).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains(&run), "list_waiting_workflows lists the run: {body}");
    assert!(
        !body.contains("sk_live_waitname"),
        "list_waiting_workflows shows the wait token"
    );

    let (status, body) = call_tool(
        &app,
        "inspect_workflow_run",
        json!({ "run_id": run, "include": ["entries", "timeline", "graph", "payloads"] }),
        Some(MCP_TOKEN),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_no_secret_wait("inspect_workflow_run", &body);

    let (status, body) = call_tool(
        &app,
        "inspect_workflow_step",
        json!({ "run_id": run, "entry_id": format!("wait:{SECRET_WAIT}") }),
        Some(MCP_TOKEN),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let reply: Value = serde_json::from_str(&body).expect("the MCP reply is JSON");
    let answer = &reply["result"]["structuredContent"];
    assert_eq!(
        answer["error"]["kind"], "notFound",
        "the token can't be confirmed by asking for its entry, whose ID is replaced too: {body}"
    );
    assert_eq!(
        answer["result"]["entries"],
        json!(["step:[redacted 1]", "wait:[redacted 2]"])
    );

    Ok(())
}

/// Attribute values the run page shows replaced: one under a secret name, one that looks like a
/// credential under a plain name.
const SECRET_ATTRIBUTE: &str = "plain-looking-9911";
const CREDENTIAL_ATTRIBUTE: &str = "tok_live_oracle_7731";
/// An attribute whose name looks like a credential. Its value is plain, and still never matched.
const CREDENTIAL_NAME: &str = "sk_live_attrname_7731";

async fn attributed_run(marker: &str) -> laravel::Result<String> {
    let run = SecretWait {
        token: format!("approval-{marker}"),
    }
    .start()
    .attribute("api_token", SECRET_ATTRIBUTE)
    .attribute("reference", CREDENTIAL_ATTRIBUTE)
    .attribute("customer", marker)
    .attribute(CREDENTIAL_NAME, "named-value-5521")
    .await?;

    Ok(run.to_string())
}

fn found(page: &spinto::contracts::Paginated<spinto::contracts::RunSummary>) -> Vec<String> {
    page.items.iter().map(|run| run.id.clone()).collect()
}

/// R2: search and the attribute filter match only values as the pages show them. A value under a
/// secret name, or one the redaction replaces, is never matched, so a guess can't be confirmed
/// one character at a time, and the total doesn't give it away either.
#[laravel::test(app = with_the_database_store_and_mcp)]
async fn search_never_confirms_a_redacted_value(app: Application) -> laravel::Result<()> {
    let operator = User::factory().operator().create().await?;
    let first = attributed_run("cust-visible-0001").await?;
    let second = attributed_run("cust-visible-0002").await?;
    let reader = Reader::new();
    let runs = |search: Option<&str>, attribute: Option<&str>| RunFilters {
        search: search.map(str::to_owned),
        attribute: attribute.map(str::to_owned),
        range: Some("all".into()),
        ..RunFilters::default()
    };

    for guess in [
        "tok_live_oracle_77",
        "oracle_77",
        CREDENTIAL_ATTRIBUTE,
        "plain-looking",
        SECRET_ATTRIBUTE,
        "named-value",
    ] {
        let page = reader.runs(&runs(Some(guess), None)).await?;
        assert!(
            page.items.is_empty(),
            "searching `{guess}` finds a run: {:?}",
            found(&page)
        );
        assert_eq!(page.total, Known::value(0), "the total for `{guess}` gives it away");
    }
    for filter in [
        format!("api_token={SECRET_ATTRIBUTE}"),
        format!("reference={CREDENTIAL_ATTRIBUTE}"),
        format!("{CREDENTIAL_NAME}=named-value-5521"),
        "[redacted 1]=named-value-5521".to_owned(),
    ] {
        match reader.runs(&runs(None, Some(&filter))).await {
            Ok(page) => assert!(page.items.is_empty(), "filtering `{filter}` finds a run"),
            Err(error) => assert!(!error.to_string().contains("oracle_7731"), "{error}"),
        }
    }

    // What the pages show is still found, and pages through.
    let page = reader.runs(&runs(Some("cust-visible"), None)).await?;
    assert_eq!(found(&page), [second.clone(), first.clone()]);
    assert_eq!(page.total, Known::value(2));
    let one = reader
        .runs(&RunFilters {
            per_page: Some(1),
            ..runs(Some("cust-visible"), None)
        })
        .await?;
    assert_eq!(found(&one), std::slice::from_ref(&second));
    let rest = reader
        .runs(&RunFilters {
            per_page: Some(1),
            cursor: one.next_cursor.clone(),
            ..runs(Some("cust-visible"), None)
        })
        .await?;
    assert_eq!(found(&rest), std::slice::from_ref(&first));
    assert_eq!(rest.next_cursor, None);
    let filtered = reader.runs(&runs(None, Some("customer=cust-visible-0001"))).await?;
    assert_eq!(found(&filtered), std::slice::from_ref(&first));

    for url in [
        "/spinto/runs?range=all&search=tok_live_oracle_77",
        "/spinto/runs?range=all&search=plain-looking",
        "/spinto/runs?range=all&attribute=api_token=plain-looking-9911",
        "/spinto/runs?range=all&attribute=sk_live_attrname_7731=named-value-5521",
    ] {
        let body = rows(&app, &operator, url).await;
        assert!(
            !body.contains(&first) && !body.contains(&second),
            "{url} confirms the guess: {body}"
        );
    }
    let body = rows(&app, &operator, "/spinto/runs?range=all&search=cust-visible").await;
    assert!(
        body.contains(&first) && body.contains(&second),
        "the page search finds what it shows"
    );

    for query in [
        "tok_live_oracle_77",
        "oracle_77",
        "plain-looking",
        "named-value",
        "attrname_77",
    ] {
        let (status, body) = call_tool(&app, "search_workflows", json!({ "query": query }), Some(MCP_TOKEN)).await;
        assert_eq!(status, 200, "{body}");
        assert!(
            !body.contains(&first) && !body.contains(&second),
            "search_workflows confirms `{query}`: {body}"
        );
    }

    Ok(())
}

/// Whether a string equal to `needle` is anywhere in the JSON value.
fn holds_string(value: &Value, needle: &str) -> bool {
    match value {
        Value::String(text) => text == needle,
        Value::Array(items) => items.iter().any(|item| holds_string(item, needle)),
        Value::Object(map) => map.values().any(|item| holds_string(item, needle)),
        _ => false,
    }
}
