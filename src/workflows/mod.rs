//! Reading the workflow runtime's records into `spinto.v1` contracts. Read-only, always.
//!
//! `laravel-rust` has no public API to list runs, so [`Reader`] reads the database store's tables,
//! whose schema the workflow guide documents, using the connection and table names in
//! `config.workflow`. It checks each run it details against the runtime's own
//! `laravel::workflow::find`.

pub mod derive;
pub mod reader;
pub mod redaction;

pub use reader::Reader;
