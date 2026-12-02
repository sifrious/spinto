use laravel::time::Timestamp;

use crate::contracts::{
    Capabilities, Overview, Paginated, RunDetail, RunFilters, RunSummary, WorkflowDefinition,
};

/// Reads runs from the configured workflow store.
#[derive(Debug, Clone)]
pub struct Reader {
    pub(crate) now: Option<Timestamp>,
}

impl Reader {
    /// A reader for the application's default workflow store.
    pub fn new() -> Self {
        Self { now: None }
    }

    /// What the store supports, and whether its tables have the columns Spinto reads.
    pub async fn capabilities(&self) -> laravel::Result<Capabilities> {
        Err(laravel::Error::msg("not implemented yet"))
    }

    pub async fn overview(&self, range: &str) -> laravel::Result<Overview> {
        let _ = range;
        Err(laravel::Error::msg("not implemented yet"))
    }

    pub async fn runs(&self, filters: &RunFilters) -> laravel::Result<Paginated<RunSummary>> {
        let _ = filters;
        Err(laravel::Error::msg("not implemented yet"))
    }

    pub async fn run(&self, id: &str) -> laravel::Result<Option<RunDetail>> {
        let _ = id;
        Err(laravel::Error::msg("not implemented yet"))
    }

    pub async fn failures(&self, filters: &RunFilters) -> laravel::Result<Paginated<RunSummary>> {
        let _ = filters;
        Err(laravel::Error::msg("not implemented yet"))
    }

    pub async fn waiting(&self, filters: &RunFilters) -> laravel::Result<Paginated<RunSummary>> {
        let _ = filters;
        Err(laravel::Error::msg("not implemented yet"))
    }

    pub async fn definitions(&self) -> laravel::Result<Vec<WorkflowDefinition>> {
        Err(laravel::Error::msg("not implemented yet"))
    }
}

impl Default for Reader {
    fn default() -> Self {
        Self::new()
    }
}
