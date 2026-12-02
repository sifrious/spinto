//! Read-only MCP access to the same records the dashboard shows: a `spinto:mcp` stdio command for
//! local agents, and an opt-in HTTP endpoint guarded by `SPINTO_MCP_TOKEN`.
//!
//! Both transports serve one [`SpintoMcp`] server, built on the official Rust SDK (`rmcp`). Its
//! tools call [`Reader`](crate::workflows::Reader), so an agent gets the dashboard's records, with
//! the dashboard's payload policy already applied, and nothing else. No tool writes anything.
//!
//! The module compiles only with the `mcp` cargo feature, which is on by default.

#[cfg(feature = "mcp")]
mod command;
#[cfg(feature = "mcp")]
mod http;
#[cfg(feature = "mcp")]
mod search;
#[cfg(feature = "mcp")]
mod server;
#[cfg(feature = "mcp")]
mod text;
#[cfg(feature = "mcp")]
mod tools;

#[cfg(feature = "mcp")]
pub use self::command::serve_stdio;
#[cfg(feature = "mcp")]
pub use self::http::{McpConfig, handle as http_handler};
#[cfg(feature = "mcp")]
pub use self::server::{LIMITS, SpintoMcp};

/// Registers the HTTP endpoint at `{SPINTO_PATH}/mcp` when `SPINTO_MCP_TOKEN` is set. Without a
/// token, or without the `mcp` feature, it registers nothing.
#[allow(unused_variables)]
pub(crate) fn register(app: &mut laravel::container::Registrar, settings: &crate::SpintoConfig) {
    #[cfg(feature = "mcp")]
    http::register(app, settings);
}
