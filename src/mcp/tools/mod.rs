//! The tool registry: every tool Spinto's MCP server offers, in groups.
//!
//! Each group is a module with its own `#[tool_router(router = …)]` impl block on
//! [`SpintoMcp`], and [`registry`] adds the groups' routers together. A new group, such as tools
//! for queue jobs or execution traces, is a new module and one more `+` in [`registry`]: the
//! server, its transports and the existing tools don't change.
//!
//! Every tool is read-only. Names describe the application-level object they read, with no
//! `spinto_` prefix, because clients already namespace tools by server name.

use rmcp::handler::server::router::tool::ToolRouter;

use super::server::SpintoMcp;

mod observations;
pub(crate) mod queues;
mod workflows;

pub use self::workflows::Include;
pub(super) use self::workflows::whole_run;

/// Every tool group's router, added together.
pub(super) fn registry() -> ToolRouter<SpintoMcp> {
    SpintoMcp::workflow_tools() + SpintoMcp::queue_tools() + SpintoMcp::observation_tools()
}
