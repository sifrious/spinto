//! Adversarial redaction and escaping checks: a run full of secrets, read back through every surface
//! Spinto has. No secret may appear in any of them, and markup in run data must stay text.
//!
//! The fixture test proves the secrets really are in the store, so the other tests can't pass by
//! reading nothing. The page and MCP tests are ignored until Spinto's page handlers pass reader
//! data and its MCP tools exist; run them with `-- --include-ignored`.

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
    let attributes: Vec<String> = db::table("workflow_attributes")
        .filter(col("run_id").eq(id.as_str()))
        .pluck("value")
        .await?;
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
#[ignore = "blocked until Spinto's page handlers pass reader data: src/dashboard/handlers render no props on main at b29ad7d"]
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

/// The MCP tools return the same records as the reader. Spinto's MCP module is a stub on this
/// branch, so this records what its tests must cover rather than guessing its API: every tool
/// that returns a run, an entry, an error or a list, called for `leaky_run()`, checked with
/// `assert_no_secrets`, plus a request without `SPINTO_MCP_TOKEN` refused before any read.
#[laravel::test(app = with_the_database_store)]
#[ignore = "blocked until the MCP module lands: src/mcp has no tools on main at b29ad7d"]
async fn mcp_never_returns_a_secret(_app: Application) {
    panic!("write against the MCP module's tools once they exist");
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
