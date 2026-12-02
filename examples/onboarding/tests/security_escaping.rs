//! Markup in data Spinto puts on a page can't escape the page's JSON script. The host flashes
//! hostile markup to the next Inertia page, and the next page is one of Spinto's, rendered by
//! Spinto's own root view, the way run data will be.

use app::models::User;
use laravel::prelude::*;
use laravel::testing::prelude::*;
use serde_json::Value;

const MARKUP: &str = r#"</script><script>alert("spinto-xss")</script>"><img src=x onerror=alert("spinto-xss")>&lt;"#;
const PAGE_SCRIPT: &str = r#"<script data-page="app" type="application/json">"#;

async fn flash_markup() -> laravel::Result<Redirect> {
    laravel::inertia::flash("toast", MARKUP)?;

    Ok(Redirect::to("/spinto"))
}

fn flash_routes(route: &mut Router) {
    route.get("/test/flash-markup", flash_markup);
}

fn with_a_route_that_flashes_markup() -> Application {
    app::testing::configure()
        .with_routing(|routing, _| {
            routing.web(flash_routes);
        })
        .create()
}

#[laravel::test(app = with_a_route_that_flashes_markup)]
async fn markup_in_page_data_cant_break_out_of_the_page_script(app: Application) -> laravel::Result<()> {
    let operator = User::factory().operator().create().await?;
    let flashed = app.get("/test/flash-markup").acting_as(&operator).await;
    flashed.assert_redirect_to("/spinto");

    let page = app
        .get("/spinto")
        .acting_as(&operator)
        .with_cookies_from(&flashed)
        .await;
    page.assert_ok();
    let html = page.text();

    for raw in [r#"<script>alert("spinto-xss")"#, "<img src=x onerror"] {
        assert!(!html.contains(raw), "the page has live markup `{raw}`");
    }
    assert_eq!(
        html.matches("<script").count(),
        3,
        "only the appearance script, the bundle and the page data"
    );

    let start = html.find(PAGE_SCRIPT).expect("the page has its data script") + PAGE_SCRIPT.len();
    let end = start + html[start..].find("</script>").expect("the data script ends");
    let data: Value = serde_json::from_str(&html[start..end]).expect("the data script holds whole, valid JSON");

    assert_eq!(data["component"], "Overview");
    assert!(
        holds_string(&data, MARKUP),
        "the markup reaches the frontend unchanged, as a string"
    );

    Ok(())
}

fn holds_string(value: &Value, needle: &str) -> bool {
    match value {
        Value::String(text) => text == needle,
        Value::Array(items) => items.iter().any(|item| holds_string(item, needle)),
        Value::Object(map) => map.values().any(|item| holds_string(item, needle)),
        _ => false,
    }
}
