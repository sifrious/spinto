//! The Streamable HTTP endpoint, `POST {SPINTO_PATH}/mcp`. It exists only when `SPINTO_MCP_TOKEN`
//! is set, answers `401` before anything is read unless the request carries that token as a
//! bearer token, and refuses browser origins it doesn't know, as the MCP transport specification
//! requires against DNS rebinding.
//!
//! It is registered outside the `web` and `api` middleware groups: it keeps no session and reads
//! no cookie, so there is no ambient credential for a cross-site request to borrow, and CSRF
//! protection has nothing to protect. The bearer token is the credential, and a browser can't
//! attach it to a forged request.

use std::sync::Arc;

use laravel::axum::body::Body;
use laravel::axum::extract::Request as HttpRequest;
use laravel::axum::http::Uri;
use laravel::config::Section;
use laravel::container::Registrar;
use laravel::context::Context;
use laravel::http::{IntoResponse, Json, Next, Request, Response, StatusCode, header, middleware};
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use serde_json::json;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::SpintoMcp;
use crate::config::SpintoConfig;

/// Settings for the HTTP endpoint, besides the token in [`SpintoConfig::mcp_token`].
#[derive(Debug, Clone, Section)]
pub struct McpConfig {
    /// `Host` values the endpoint answers besides `APP_URL`'s host and the loopback names, such as
    /// `spinto.internal` or `spinto.internal:8080`.
    #[env("SPINTO_MCP_ALLOWED_HOSTS", separator = ",")]
    pub allowed_hosts: Vec<String>,
    /// Browser origins that may call the endpoint besides `APP_URL`'s, such as
    /// `https://tools.example.com:443`. A request with any other `Origin` header gets `403`;
    /// requests without one, as MCP clients send them, are unaffected.
    #[env("SPINTO_MCP_ALLOWED_ORIGINS", separator = ",")]
    pub allowed_origins: Vec<String>,
}

pub fn register(app: &mut Registrar, settings: &SpintoConfig) {
    if configured_token(settings).is_none() {
        return;
    }

    let path = format!("{}/mcp", settings.path.trim_end_matches('/'));

    app.routing().routes(move |route| {
        // Every method reaches the token check first; the transport then answers anything but
        // `POST` with `405`, as the specification asks of a server without sessions. Every answer,
        // a refusal included, carries the pages' private headers: never cached, indexed, framed
        // or sniffed, and no referrer beyond the origin.
        route
            .any(&path, handle)
            .middleware(crate::dashboard::security_headers)
            .middleware(require_token);
    });
}

fn configured_token(settings: &SpintoConfig) -> Option<&str> {
    settings
        .mcp_token
        .as_deref()
        .map(str::trim)
        .filter(|token| !token.is_empty())
}

/// Refuses every request without the configured bearer token, before the body is read.
#[middleware]
pub async fn require_token(request: Request, next: Next) -> laravel::Result<Response> {
    let settings = laravel::config().section::<SpintoConfig>().clone();
    let allowed = match (configured_token(&settings), request.bearer_token()) {
        (Some(expected), Some(presented)) => tokens_match(expected, presented),
        _ => false,
    };

    if !allowed {
        return Ok(unauthorized());
    }

    Ok(next.run(request).await)
}

/// Compares SHA-256 digests in constant time, so neither the token's content nor its length
/// shows in how long a refusal takes.
fn tokens_match(expected: &str, presented: &str) -> bool {
    let expected = Sha256::digest(expected.as_bytes());
    let presented = Sha256::digest(presented.as_bytes());

    expected.as_slice().ct_eq(presented.as_slice()).into()
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, "Bearer")],
        Json(json!({
            "error": "unauthorized",
            "message": "Send the token in SPINTO_MCP_TOKEN as `Authorization: Bearer <token>`.",
        })),
    )
        .into_response()
}

/// `POST {SPINTO_PATH}/mcp`: one JSON-RPC message, answered with one JSON response. No sessions,
/// so any instance of the application can answer any request.
pub async fn handle(request: HttpRequest) -> Response {
    let Some(context) = Context::current() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let service = StreamableHttpService::new(
        move || Ok(SpintoMcp::for_context(context.clone())),
        Arc::new(NeverSessionManager::default()),
        transport_config(),
    );

    service.handle(request).await.map(Body::new).into_response()
}

fn transport_config() -> StreamableHttpServerConfig {
    let config = laravel::config();
    let mcp = config.section::<McpConfig>();
    let app_url = config.app.url.parse::<Uri>().ok();

    let mut hosts: Vec<String> = ["localhost", "127.0.0.1", "::1"].map(String::from).to_vec();
    let mut origins = Vec::new();

    if let Some(url) = &app_url
        && let (Some(scheme), Some(host)) = (url.scheme_str(), url.host())
    {
        let port = url
            .port_u16()
            .unwrap_or(if scheme == "https" { 443 } else { 80 });

        hosts.push(host.to_owned());
        origins.push(format!("{scheme}://{host}:{port}"));
    }

    hosts.extend(
        mcp.allowed_hosts
            .iter()
            .map(|host| host.trim().to_owned())
            .filter(|host| !host.is_empty()),
    );
    origins.extend(
        mcp.allowed_origins
            .iter()
            .map(|origin| origin.trim().to_owned())
            .filter(|origin| !origin.is_empty()),
    );

    StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_sse_keep_alive(None)
        .with_sse_retry(None)
        .with_allowed_hosts(hosts)
        .with_allowed_origins(origins)
        .enforce_origin_validation()
}

#[cfg(test)]
mod tests {
    use super::tokens_match;

    #[test]
    fn only_the_exact_token_matches() {
        assert!(tokens_match("s3cret-token", "s3cret-token"));
        assert!(!tokens_match("s3cret-token", "s3cret-tokeN"));
        assert!(!tokens_match("s3cret-token", "s3cret-token "));
        assert!(!tokens_match("s3cret-token", ""));
    }
}
