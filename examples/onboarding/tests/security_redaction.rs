//! Adversarial redaction and escaping checks: a run full of secrets, read back through every surface
//! Spinto has. No secret may appear in any of them, and markup in run data must stay text.
//!
//! The surface tests need Spinto's reader and run pages. While those are stubs they are ignored;
//! run them with `cargo test --test security_redaction -- --include-ignored` once they land. The
//! fixture test runs now, so the secrets are known to be in the store the surfaces read.

use app::models::User;
use laravel::context;
use laravel::db::{self, col};
use laravel::queue::Queueable;
use laravel::testing::prelude::*;
use laravel::workflow::{self, Run, RunId, workflow};
use serde_json::{Value, json};
use spinto::contracts::RunFilters;
use spinto::workflows::Reader;

const BLOCKED: &str =
    "blocked until the reader and run pages land: Reader::run returns `not implemented yet` on this branch";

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
                "session": { "tokens": [{ "refresh_token": JWT }, { "kind": "plain" }] },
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
                "credentials": [{ "api_key": API_KEY }, { "password": "hunter2-fixture-password" }],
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
#[ignore = "blocked until the reader and run pages land: Reader::run returns `not implemented yet` on this branch"]
async fn the_reader_never_returns_a_secret(_app: Application) -> laravel::Result<()> {
    let _ = BLOCKED;
    let run = leaky_run().await?;
    let reader = Reader::new();

    let detail = reader.run(&run.to_string()).await?.expect("the reader finds the run");
    let detail = serde_json::to_string(&detail).expect("the detail serializes");
    assert_no_secrets("Reader::run", &detail);
    assert!(detail.contains(VISIBLE), "Reader::run hides benign input");
    assert!(detail.contains(VISIBLE_OUTPUT), "Reader::run hides benign step output");
    assert!(
        detail.contains(ERROR_TEXT),
        "Reader::run drops the error text instead of redacting it"
    );
    assert!(detail.contains("\"customer\""), "Reader::run hides benign attributes");

    for (surface, list) in [
        ("Reader::runs", reader.runs(&RunFilters::default()).await?),
        ("Reader::failures", reader.failures(&RunFilters::default()).await?),
    ] {
        let list = serde_json::to_string(&list).expect("the list serializes");
        assert_no_secrets(surface, &list);
        assert!(list.contains(&run.to_string()), "{surface} doesn't list the run");
    }

    Ok(())
}

#[laravel::test(app = with_the_database_store)]
#[ignore = "blocked until the reader and run pages land: Reader::run returns `not implemented yet` on this branch"]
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
    let json = page.to_string();
    assert_no_secrets("the run page's Inertia JSON", &json);
    assert!(
        json.contains(MARKUP),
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
#[ignore = "blocked until the MCP module lands: src/mcp has no tools on this branch"]
async fn mcp_never_returns_a_secret(_app: Application) {
    panic!("write against the MCP module's tools once they exist");
}
