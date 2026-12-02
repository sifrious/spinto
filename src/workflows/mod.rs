//! Reading the workflow runtime's records into `spinto.v1` contracts. Read-only, always.
//!
//! `laravel-rust` has no public API to list runs, so [`Reader`] reads the database store's tables,
//! whose schema the workflow guide documents, using the connection and table names in
//! `config.workflow`. It checks each run it details against the runtime's own
//! `laravel::workflow::find`. `docs/architecture/reader.md` describes every derived field.

pub mod derive;
pub(crate) mod facts;
pub mod reader;
pub mod redaction;
pub mod rows;
mod store;

pub use reader::{Reader, ReaderError};
pub use redaction::PayloadPolicy;
pub(crate) use store::check_tables;
