//! A host application for Spinto's security tests: no database, no users, and an `Authorize` the
//! test picks.

#![allow(dead_code)]

use laravel::foundation::ApplicationBuilder;
use laravel::http::Request;
use laravel::testing::prelude::*;
use spinto::{Authorize, Spinto};

/// Every page Spinto serves, including a run that doesn't exist.
pub const PAGES: [&str; 6] = [
    "/spinto",
    "/spinto/runs",
    "/spinto/runs/0190a0b0-0000-7000-8000-000000000000",
    "/spinto/failures",
    "/spinto/waiting",
    "/spinto/workflows",
];

/// The header a test sends to be let in by [`AllowWithHeader`].
pub const ACCESS_HEADER: &str = "x-test-access";

/// Lets in requests that carry `x-test-access: allow`, and no one else.
pub struct AllowWithHeader;

impl Authorize for AllowWithHeader {
    async fn authorize(&self, request: &Request) -> laravel::Result<bool> {
        Ok(request.header(ACCESS_HEADER) == Some("allow"))
    }
}

/// An `Authorize` whose check fails, such as when its database query does.
pub struct Failing;

impl Authorize for Failing {
    async fn authorize(&self, _request: &Request) -> laravel::Result<bool> {
        Err(laravel::Error::msg(
            "the access check couldn't reach its database",
        ))
    }
}

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "false"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("WORKFLOW_STORE", "memory"),
            ("OTEL_SDK_DISABLED", "true"),
            ("INERTIA_SSR", "false"),
        ])
}

/// A host that registered Spinto without an `Authorize`.
pub fn without_authorize() -> Application {
    configure()
        .with_providers(|providers| {
            providers.add(Spinto::new());
        })
        .create()
}

/// A host whose `Authorize` lets in requests with the access header.
pub fn with_header_access() -> Application {
    configure()
        .with_providers(|providers| {
            providers.add(Spinto::new().authorize(AllowWithHeader));
        })
        .create()
}

/// A host whose `Authorize` fails.
pub fn with_failing_access() -> Application {
    configure()
        .with_providers(|providers| {
            providers.add(Spinto::new().authorize(Failing));
        })
        .create()
}

/// The text between `<script data-page="app" type="application/json">` and its `</script>`.
pub fn page_script(html: &str) -> &str {
    html.split_once(r#"<script data-page="app" type="application/json">"#)
        .and_then(|(_, rest)| rest.split_once("</script>"))
        .map_or("", |(json, _)| json)
}
