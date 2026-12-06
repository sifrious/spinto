//! Every Spinto response is uncacheable, unindexed and unframeable, and its pages run only the
//! scripts Spinto ships, under a nonce that changes with every request.

mod security_support;

use laravel::testing::prelude::*;
use security_support::{ACCESS_HEADER, PAGES, page_script};

/// The nonce in a page's `Content-Security-Policy`, from `script-src 'self' 'nonce-…'`.
fn policy_nonce(policy: &str) -> String {
    policy
        .split(';')
        .map(str::trim)
        .find_map(|directive| directive.strip_prefix("script-src "))
        .and_then(|sources| {
            sources
                .split_whitespace()
                .find_map(|source| source.strip_prefix("'nonce-"))
        })
        .and_then(|nonce| nonce.strip_suffix('\''))
        .unwrap_or_else(|| panic!("no script nonce in {policy}"))
        .to_owned()
}

fn assert_private(response: &laravel::testing::TestResponse) {
    response
        .assert_header("cache-control", "no-store, private")
        .assert_header("x-robots-tag", "noindex, nofollow")
        .assert_header("referrer-policy", "same-origin")
        .assert_header("x-frame-options", "DENY")
        .assert_header("x-content-type-options", "nosniff")
        .assert_header_contains("content-security-policy", "frame-ancestors 'none'");
}

#[laravel::test(app = security_support::with_header_access)]
async fn pages_are_private_and_run_only_spintos_own_scripts(app: Application) {
    for page in PAGES {
        let response = app.get(page).header(ACCESS_HEADER, "allow").await;
        // The run in `PAGES` doesn't exist, so its page is Spinto's own 404 page. It must be as
        // private as every other page.
        if page.starts_with("/spinto/runs/") {
            response.assert_not_found();
        } else {
            response.assert_ok();
        }
        assert_private(&response);

        let policy = response
            .header("content-security-policy")
            .expect("a policy")
            .to_owned();
        for directive in [
            "default-src 'self'",
            "object-src 'none'",
            "base-uri 'none'",
            "form-action 'self'",
            "connect-src 'self'",
        ] {
            assert!(
                policy.contains(directive),
                "{page}: `{directive}` missing from {policy}"
            );
        }
        assert!(!policy.contains("unsafe-inline"), "{page}: {policy}");
        assert!(!policy.contains("unsafe-eval"), "{page}: {policy}");

        let nonce = policy_nonce(&policy);
        assert!(
            nonce.len() >= 32,
            "{page}: the nonce `{nonce}` is too short to be unguessable"
        );

        let html = response.text();
        let tagged = format!(r#"nonce="{nonce}""#);
        assert_eq!(
            html.matches(&tagged).count(),
            3,
            "{page}: the appearance script, the stylesheet and the app script carry the nonce"
        );

        let inline_scripts = html.matches("<script>").count() + html.matches("<script ").count()
            - html.matches(r#"<script type="module""#).count()
            - html.matches("<script data-page=").count();
        assert_eq!(
            inline_scripts, 1,
            "{page}: only the appearance script runs inline"
        );

        response.assert_inertia().equals("cspNonce", nonce.as_str());
    }
}

#[laravel::test(app = security_support::with_header_access)]
async fn every_request_gets_a_new_nonce(app: Application) {
    let first = app.get("/spinto").header(ACCESS_HEADER, "allow").await;
    let second = app.get("/spinto").header(ACCESS_HEADER, "allow").await;

    let first = policy_nonce(first.header("content-security-policy").expect("a policy"));
    let second = policy_nonce(second.header("content-security-policy").expect("a policy"));

    assert_ne!(first, second);
}

#[laravel::test(app = security_support::with_header_access)]
async fn inertia_visits_and_partial_reloads_are_private_too(app: Application) {
    let page = app.get("/spinto/runs").header(ACCESS_HEADER, "allow").await;
    page.assert_ok();

    let reload = page.assert_inertia().reload_only(&["spinto"]).await;
    reload.has("spinto");

    let visit = app
        .get("/spinto/runs")
        .header(ACCESS_HEADER, "allow")
        .header("x-inertia", "true")
        .header("x-requested-with", "XMLHttpRequest")
        .await;
    visit.assert_header_present("x-inertia");
    assert_private(&visit);
}

#[laravel::test(app = security_support::with_header_access)]
async fn refusals_are_private_and_unframeable(app: Application) {
    for page in PAGES {
        let response = app.get(page).await;
        response.assert_forbidden();
        assert_private(&response);
        response.assert_header("content-security-policy", "frame-ancestors 'none'");
    }
}

#[laravel::test(app = security_support::with_header_access)]
async fn markup_in_the_url_stays_data_in_the_page(app: Application) {
    let hostile = r#"</script><script>alert(1)</script>"><img src=x onerror=alert(2)>"#;
    let encoded: String = hostile
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect();

    let response = app
        .get(format!("/spinto/runs?search={encoded}&attribute={encoded}"))
        .header(ACCESS_HEADER, "allow")
        .await;
    response.assert_ok();

    let html = response.text();
    for fragment in [
        "<script>alert(1)",
        "</script><script>",
        "<img src=x",
        "onerror=alert(2)>",
    ] {
        assert!(
            !html.contains(fragment),
            "the page's markup contains `{fragment}`"
        );
    }

    let script = page_script(&html);
    assert!(
        !script.contains('<'),
        "the page data must not hold a raw `<`: {script}"
    );
    let data: serde_json::Value = serde_json::from_str(script).expect("the page data is JSON");
    assert!(data["url"].is_string(), "{data}");
}

const HOSTILE_NAME: &str =
    r#"</title></script><script>alert(1)</script>"><img src=x onerror=alert(2)>"#;

fn with_a_hostile_app_name() -> Application {
    security_support::configure()
        .with_env("APP_NAME", HOSTILE_NAME)
        .with_providers(|providers| {
            providers.add(spinto::Spinto::new().authorize(security_support::AllowWithHeader));
        })
        .create()
}

#[laravel::test(app = with_a_hostile_app_name)]
async fn markup_in_the_head_and_page_data_renders_as_text(app: Application) {
    let response = app.get("/spinto").header(ACCESS_HEADER, "allow").await;
    response.assert_ok();

    let html = response.text();
    for fragment in [
        "<script>alert(1)",
        "</script><script>",
        "<img src=x",
        "onerror=alert(2)>",
    ] {
        assert!(
            !html.contains(fragment),
            "the page's markup contains `{fragment}`:\n{html}"
        );
    }
    assert_eq!(
        html.matches("</title>").count(),
        html.matches("<title").count(),
        "a title was closed early"
    );

    let script = page_script(&html);
    assert!(
        !script.contains('<'),
        "the page data must not hold a raw `<`: {script}"
    );
    let data: serde_json::Value = serde_json::from_str(script).expect("the page data is JSON");
    let head = data["props"]["head"].to_string();
    assert!(
        head.contains("&lt;/title&gt;&lt;/script&gt;&lt;script&gt;alert(1)&lt;/script&gt;"),
        "the head markup Inertia inserts must hold the name as escaped text: {head}"
    );
}

/// The bundle holds no data, and its address changes with its content, so a browser keeps it for a
/// year and asks again only after an upgrade.
#[laravel::test(app = security_support::with_header_access)]
async fn the_bundle_is_kept_by_its_hash(app: Application) {
    let page = app.get("/spinto").header(ACCESS_HEADER, "allow").await;
    let html = page.text();
    let assets: Vec<&str> = html
        .split('"')
        .filter(|part| part.contains("/vendor/spinto/") && part.contains("?id="))
        .collect();
    assert!(
        assets.iter().any(|asset| asset.contains("app.js"))
            && assets.iter().any(|asset| asset.contains("app.css")),
        "{assets:?}"
    );

    for asset in assets {
        app.get(asset)
            .await
            .assert_ok()
            .assert_header("cache-control", "public, max-age=31536000, immutable");
        // Without its hash, the address outlives an upgrade, so the browser has to ask.
        let (address, _) = asset.split_once('?').expect("a hash");
        app.get(address)
            .await
            .assert_ok()
            .assert_header("cache-control", "no-cache");
    }
}
