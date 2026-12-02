use laravel::http::{HeaderValue, Next, Request, Response, StatusCode, header, middleware};
use laravel::inertia::{self, Props, RootPage, props};
use laravel::view::{self, Html};

use crate::config::SpintoConfig;

/// Renders Spinto's pages in its own document with its own prebuilt assets, so the host's
/// frontend, Vite setup and root view are never involved.
pub struct SpintoInertia;

impl inertia::Middleware for SpintoInertia {
    fn root_view(&self, page: &RootPage<'_>) -> laravel::Result<Html> {
        // Tells `security_headers` that Spinto rendered this document, whatever its status.
        laravel::context::add_hidden(SPINTO_DOCUMENT, true);
        let script = laravel::url::vendor_asset("spinto", "app.js");
        let style = laravel::url::vendor_asset("spinto", "app.css");
        let nonce = view::csp_nonce()
            .map(|nonce| format!(r#" nonce="{}""#, attribute(&nonce)))
            .unwrap_or_default();

        Ok(Html::raw(format!(
            r#"<!DOCTYPE html>
<html lang="en" class="h-full">
    <head>
        <meta charset="utf-8">
        <meta name="viewport" content="width=device-width, initial-scale=1">
        <meta name="robots" content="noindex, nofollow">
        <script{nonce}>
            (() => {{
                const stored = localStorage.getItem('flux.appearance');
                const dark = stored === 'dark' || ((!stored || stored === 'system') && matchMedia('(prefers-color-scheme: dark)').matches);
                document.documentElement.classList.toggle('dark', dark);
            }})();
        </script>
        <link rel="stylesheet" href="{style}"{nonce}>
        <script type="module" src="{script}"{nonce}></script>
        {head}
    </head>
    <body class="h-full antialiased">
        {body}
    </body>
</html>"#,
            style = attribute(&style),
            script = attribute(&script),
            head = page.head(),
            body = page.body(),
        )))
    }

    /// Every page also gets `cspNonce`, the page's Content Security Policy nonce, which Flux's
    /// Inertia provider reads by that name. The style elements Inertia adds, such as the progress
    /// bar's, take the nonce from the root view's scripts instead: `createInertiaApp({ nonce })`
    /// needs it before Inertia reads the page.
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let settings = laravel::config().section::<SpintoConfig>().clone();
        let _ = request;

        Ok(props! {
            spinto => super::handlers::shared(&settings),
            cspNonce => view::csp_nonce(),
        })
    }
}

/// The hidden context key `root_view` sets when Spinto renders a full document.
const SPINTO_DOCUMENT: &str = "spinto.document";

/// Security headers for every Spinto response, refusals included, and the per-request nonce
/// that the root view's scripts carry.
///
/// Pages show workflow data, so nothing is cached, indexed, framed, or sent on as a referrer.
/// The strict `Content-Security-Policy` goes on every document Spinto's root view rendered,
/// including its own 404 and 503 run pages, and on every other successful response. Error pages
/// that come from the host's error handler get just `frame-ancestors`, so their own inline styles
/// and scripts keep working.
#[middleware]
pub async fn security_headers(request: Request, next: Next) -> Response {
    // A host with a policy of its own may have set a nonce already. Sharing it keeps both
    // policies satisfied, as long as it is safe to put in an attribute.
    let nonce = view::csp_nonce()
        .filter(|nonce| is_nonce(nonce))
        .unwrap_or_else(|| laravel::str::random(32));
    view::use_csp_nonce(&nonce);

    let inertia_visit = request.header("x-inertia").is_some();
    let mut response = next.run(request).await;

    if inertia_visit {
        leave_inertia_on_redirect(&mut response);
    }

    let spinto_document = laravel::context::get_hidden::<bool>(SPINTO_DOCUMENT).unwrap_or(false);
    let policy = if spinto_document || response.status().is_success() {
        content_security_policy(&nonce)
    } else {
        "frame-ancestors 'none'".to_owned()
    };

    let headers = response.headers_mut();
    for (name, value) in [
        ("content-security-policy", policy.as_str()),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "same-origin"),
        ("x-robots-tag", "noindex, nofollow"),
        ("cache-control", "no-store, private"),
        ("x-content-type-options", "nosniff"),
    ] {
        if let Ok(value) = HeaderValue::from_str(value) {
            headers.insert(name, value);
        }
    }

    response
}

/// The policy for Spinto's pages: its own prebuilt script and stylesheet, the inline appearance
/// script and any style element that carries the nonce, and nothing from anywhere else.
#[must_use]
pub fn content_security_policy(nonce: &str) -> String {
    [
        "default-src 'self'".to_owned(),
        format!("script-src 'self' 'nonce-{nonce}'"),
        format!("style-src 'self' 'nonce-{nonce}'"),
        "img-src 'self' data:".to_owned(),
        "font-src 'self' data:".to_owned(),
        "connect-src 'self'".to_owned(),
        "object-src 'none'".to_owned(),
        "base-uri 'none'".to_owned(),
        "form-action 'self'".to_owned(),
        "frame-ancestors 'none'".to_owned(),
    ]
    .join("; ")
}

/// Turns a redirect answering an Inertia visit into a full page visit, the Inertia protocol's
/// `409` with `X-Inertia-Location`. A guest sent to the host's login page would otherwise get the
/// host's login page as Inertia JSON, for a component Spinto's frontend doesn't have.
fn leave_inertia_on_redirect(response: &mut Response) {
    if !response.status().is_redirection() {
        return;
    }

    let Some(location) = response.headers().get(header::LOCATION).cloned() else {
        return;
    };

    let mut visit = Response::new(StatusCode::CONFLICT);
    visit.headers_mut().insert("x-inertia-location", location);
    *response = visit;
}

/// Whether a nonce is plain enough to sit in an attribute and a header: base64 or base64url.
fn is_nonce(nonce: &str) -> bool {
    !nonce.is_empty()
        && nonce.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=' | b'-' | b'_')
        })
}

/// Escapes a value for a double-quoted HTML attribute.
fn attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
