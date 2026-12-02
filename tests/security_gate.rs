//! Spinto refuses every request its host's `Authorize` doesn't allow, and a refusal carries nothing
//! from the workflow store.

mod security_support;

use laravel::testing::prelude::*;
use security_support::{ACCESS_HEADER, PAGES};

#[laravel::test(app = security_support::without_authorize)]
async fn without_an_authorize_every_page_is_refused(app: Application) {
    for page in PAGES {
        app.get(page)
            .await
            .assert_forbidden()
            .assert_dont_see("data-page")
            .assert_dont_see("spinto.v1");

        app.get(page)
            .header(ACCESS_HEADER, "allow")
            .await
            .assert_forbidden();
    }
}

#[laravel::test(app = security_support::with_header_access)]
async fn requests_the_host_refuses_get_a_403_without_data(app: Application) {
    for page in PAGES {
        app.get(page)
            .await
            .assert_forbidden()
            .assert_dont_see("data-page")
            .assert_dont_see("spinto.v1");

        app.get(page)
            .header(ACCESS_HEADER, "deny")
            .await
            .assert_forbidden();
    }
}

#[laravel::test(app = security_support::with_header_access)]
async fn json_and_inertia_requests_the_host_refuses_get_a_403_without_data(app: Application) {
    for page in PAGES {
        let json = app.get(page).header("accept", "application/json").await;
        json.assert_forbidden()
            .assert_dont_see("spinto.v1")
            .assert_dont_see("component");
        assert_eq!(json.json().get("props"), None);

        app.get(page)
            .header("x-inertia", "true")
            .header("x-requested-with", "XMLHttpRequest")
            .await
            .assert_forbidden()
            .assert_header_missing("x-inertia")
            .assert_dont_see("spinto.v1");
    }
}

#[laravel::test(app = security_support::with_header_access)]
async fn requests_the_host_allows_reach_the_dashboard(app: Application) {
    app.get("/spinto")
        .header(ACCESS_HEADER, "allow")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Overview")
        .equals("spinto.contractVersion", "spinto.v1")
        .equals("spinto.readOnly", true);
}

#[laravel::test(app = security_support::with_failing_access)]
async fn an_authorize_that_fails_is_never_read_as_a_yes(app: Application) {
    for page in PAGES {
        app.get(page)
            .await
            .assert_server_error()
            .assert_dont_see("data-page")
            .assert_dont_see("spinto.v1");
    }
}

#[laravel::test]
async fn a_disabled_dashboard_serves_nothing() {
    let app = security_support::configure()
        .with_env("SPINTO_ENABLED", "false")
        .with_providers(|providers| {
            providers.add(spinto::Spinto::new().authorize(security_support::AllowWithHeader));
        })
        .create();

    app.get("/spinto")
        .header(ACCESS_HEADER, "allow")
        .await
        .assert_not_found();
}

#[laravel::test(app = security_support::with_header_access)]
async fn spinto_registers_only_get_routes(app: Application) {
    let listed = app.command("route:list --json --path=spinto").await;
    listed.assert_successful();

    let routes: serde_json::Value =
        serde_json::from_str(listed.output()).expect("route:list --json prints JSON");
    let routes = routes.as_array().expect("route:list --json prints a list");

    assert!(
        routes.len() >= PAGES.len() - 1,
        "expected Spinto's routes, got {routes:#?}"
    );

    for route in routes {
        let methods: Vec<&str> = route["methods"]
            .as_array()
            .unwrap_or_else(|| panic!("route:list --json lists each route's methods: {route}"))
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect();

        assert!(
            methods
                .iter()
                .all(|method| matches!(*method, "GET" | "HEAD")),
            "Spinto must stay read-only, but {route} accepts {methods:?}"
        );
    }
}

#[laravel::test]
async fn an_unknown_payload_policy_stops_the_boot() {
    let error = security_support::configure()
        .with_env("SPINTO_PAYLOADS", "everything")
        .with_providers(|providers| {
            providers.add(spinto::Spinto::new().authorize(security_support::AllowWithHeader));
        })
        .create()
        .boot()
        .await
        .expect_err("an unknown payload policy should stop the boot")
        .to_string();

    assert!(error.contains("SPINTO_PAYLOADS"), "{error}");
}

#[laravel::test]
async fn a_payload_policy_is_read_the_way_the_reader_reads_it() {
    security_support::configure()
        .with_env("SPINTO_PAYLOADS", " Hidden ")
        .with_providers(|providers| {
            providers.add(spinto::Spinto::new().authorize(security_support::AllowWithHeader));
        })
        .create()
        .boot()
        .await
        .expect("` Hidden ` is the hidden policy, as the reader reads it");
}

#[laravel::test]
async fn a_path_without_a_leading_slash_stops_the_boot() {
    let error = security_support::configure()
        .with_env("SPINTO_PATH", "spinto")
        .with_providers(|providers| {
            providers.add(spinto::Spinto::new().authorize(security_support::AllowWithHeader));
        })
        .create()
        .boot()
        .await
        .expect_err("a relative path should stop the boot")
        .to_string();

    assert!(error.contains("SPINTO_PATH"), "{error}");
}

#[laravel::test]
async fn a_missing_authorize_warns_but_boots() {
    security_support::configure()
        .with_providers(|providers| {
            providers.add(spinto::Spinto::new());
        })
        .create()
        .boot()
        .await
        .expect("a missing Authorize refuses requests; it doesn't stop the host");
}
