//! Expected behaviors the host application declares ride on [`EvidenceCheck`](super::EvidenceCheck),
//! beside Spinto's own checks against the store and the runtime. A host's check has an ID that
//! starts with [`EXPECTATION_PREFIX`]; Spinto's own never do. Its `detail` names the expected
//! value, the observed value and the records it compared. The TypeScript mirror is
//! `resources/js/contracts/checks.ts`.

use serde::{Deserialize, Serialize};

use super::{EvidenceCheck, RunSummary};

/// The ID prefix of a check the host declared, as in `expectation:Welcome pack builds within 10 s`.
pub const EXPECTATION_PREFIX: &str = "expectation:";

/// One workflow's declared behaviors and their results on its latest finished runs, evaluated when
/// read. Nothing about it is stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowBehaviors {
    pub workflow: String,
    /// The labels of the behaviors declared for the workflow, in the order they were declared.
    pub behaviors: Vec<String>,
    /// Its newest finished runs first.
    pub runs: Vec<BehaviorRun>,
}

/// A finished run and the result of each behavior declared for its workflow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorRun {
    pub run: RunSummary,
    /// One check per behavior, in the order of [`WorkflowBehaviors::behaviors`].
    pub checks: Vec<EvidenceCheck>,
}
