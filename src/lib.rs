//! Spinto: a dashboard for Laravel for Rust durable workflows.
//!
//! Register the provider in `src/app.rs` and tell it who may look:
//!
//! ```ignore
//! Application::configure().with_providers(|providers| {
//!     providers.add(spinto::Spinto::new().authorize(SpintoAccess));
//! })
//! ```
//!
//! Spinto reads the workflow store's tables and never writes to them.

pub mod checks;
pub mod config;
pub mod contracts;
mod cursor;
mod dashboard;
pub mod exports;
pub mod mcp;
pub mod observations;
mod provider;
pub mod queues;
pub mod workflows;

pub use config::SpintoConfig;
pub use provider::{Authorize, Spinto};
