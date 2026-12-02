//! Expected behaviors: rules the host application declares about its workflows' runs.
//!
//! A [`Behavior`] names its workflow and a label, and is a pure function from a run's
//! [`RunDetail`] to a [`Verdict`]: pass, fail, blocked or not run, with the expected value, the
//! observed value and the records it compared. Declare behaviors on the provider:
//!
//! ```ignore
//! providers.add(spinto::Spinto::new().authorize(SpintoAccess).expect(checks::behaviors()));
//! ```
//!
//! Each time Spinto reads a run for its page or for the MCP `inspect_workflow_run` tool, it
//! evaluates the behaviors declared for the run's workflow and adds the results to the run's
//! evidence. Results are computed, never stored. A result never changes the run's status, and
//! Spinto never reads the run's status to decide a result.

use std::sync::Arc;

use laravel::container::Registrar;

use crate::contracts::checks::{BehaviorRun, EXPECTATION_PREFIX, WorkflowBehaviors};
use crate::contracts::{
    CheckOutcome, Entry, EvidenceCheck, Known, Provenance, RunDetail, RunSummary, Source,
};

type Check = dyn Fn(&RunDetail) -> Verdict + Send + Sync;

/// A rule about the runs of one workflow.
#[derive(Clone)]
pub struct Behavior {
    workflow: String,
    label: String,
    check: Arc<Check>,
}

impl Behavior {
    /// A behavior of the workflow registered as `workflow`, such as `customers.onboard`. The label
    /// names it on the run page and in its check's ID, so give each behavior of a workflow its own.
    pub fn new(
        workflow: impl Into<String>,
        label: impl Into<String>,
        check: impl Fn(&RunDetail) -> Verdict + Send + Sync + 'static,
    ) -> Self {
        Self {
            workflow: workflow.into(),
            label: label.into(),
            check: Arc::new(check),
        }
    }
}

/// What a behavior found in one run.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    pub outcome: CheckOutcome,
    /// In the host's words, such as `at most 10 s`.
    pub expected: String,
    /// What the run showed, such as `20.0 s`, or why the run doesn't show it.
    pub observed: Known<String>,
    /// The records the behavior read.
    pub compared: Vec<Compared>,
}

impl Verdict {
    pub fn new(
        outcome: CheckOutcome,
        expected: impl Into<String>,
        observed: Known<String>,
    ) -> Self {
        Self {
            outcome,
            expected: expected.into(),
            observed,
            compared: Vec::new(),
        }
    }

    /// Names a record the behavior read: an [`Entry`], or the run's [`RunSummary`].
    #[must_use]
    pub fn compared(mut self, record: impl Into<Compared>) -> Self {
        self.compared.push(record.into());
        self
    }
}

/// One record a behavior read: a journal entry, or the run itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compared {
    /// The entry's ID, such as `step:build welcome pack`, or `None` for the run.
    pub entry_id: Option<String>,
    pub provenance: Provenance,
}

impl From<&Entry> for Compared {
    fn from(entry: &Entry) -> Self {
        Self {
            entry_id: Some(entry.id.clone()),
            provenance: entry.provenance.clone(),
        }
    }
}

impl From<&RunSummary> for Compared {
    fn from(run: &RunSummary) -> Self {
        Self {
            entry_id: None,
            provenance: run.provenance.clone(),
        }
    }
}

/// The workflows behaviors were declared for, each with its behaviors' labels, in the order the
/// first behavior of each was declared.
pub fn declared_workflows(behaviors: &[Behavior]) -> Vec<(String, Vec<String>)> {
    let mut workflows: Vec<(String, Vec<String>)> = Vec::new();
    for behavior in behaviors {
        match workflows
            .iter_mut()
            .find(|(workflow, _)| *workflow == behavior.workflow)
        {
            Some((_, labels)) => labels.push(behavior.label.clone()),
            None => workflows.push((behavior.workflow.clone(), vec![behavior.label.clone()])),
        }
    }

    workflows
}

/// One workflow's behaviors evaluated on each of its runs, as `evaluate` evaluates them for the run
/// page. `runs` should be the workflow's runs, newest first; a run of another workflow gets no
/// checks.
pub fn results(behaviors: &[Behavior], workflow: &str, runs: &[RunDetail]) -> WorkflowBehaviors {
    WorkflowBehaviors {
        workflow: workflow.to_owned(),
        behaviors: behaviors
            .iter()
            .filter(|behavior| behavior.workflow == workflow)
            .map(|behavior| behavior.label.clone())
            .collect(),
        runs: runs
            .iter()
            .filter(|detail| detail.run.workflow == workflow)
            .map(|detail| BehaviorRun {
                run: detail.run.clone(),
                checks: evaluate(behaviors, detail),
            })
            .collect(),
    }
}

/// How the detail of a result starts when missing records block it.
pub(crate) const WITHHELD: &str = "The records Spinto read";

/// The checks for the behaviors declared for the run's workflow, in the order they were declared.
///
/// A pass or a failure is blocked when the run's evidence is missing whole records, such as the
/// entries past the journal's limit: the behavior can't see what it wasn't given, and a record it
/// expects may be one of those. The check says what the records that were read showed.
pub fn evaluate(behaviors: &[Behavior], detail: &RunDetail) -> Vec<EvidenceCheck> {
    behaviors
        .iter()
        .filter(|behavior| behavior.workflow == detail.run.workflow)
        .map(|behavior| {
            let verdict = (behavior.check)(detail);
            let missing = detail
                .facts
                .evidence
                .missing_records()
                .filter(|_| {
                    matches!(verdict.outcome, CheckOutcome::Pass | CheckOutcome::Fail)
                });
            let (outcome, text) = match missing {
                Some(gap) => (
                    CheckOutcome::Blocked,
                    format!(
                        "{WITHHELD} {} it, but others are missing, so the result isn't known. {} {}",
                        if verdict.outcome == CheckOutcome::Pass { "pass" } else { "fail" },
                        gap.detail,
                        describe(&verdict)
                    ),
                ),
                None => (verdict.outcome, describe(&verdict)),
            };

            EvidenceCheck {
                id: format!("{EXPECTATION_PREFIX}{}", behavior.label),
                label: behavior.label.clone(),
                outcome,
                detail: text,
                source: Source::Derived,
            }
        })
        .collect()
}

/// `Expected at most 10 s; observed 20.0 s. Compared step:build welcome pack (workflow_steps: run_id=…).`
fn describe(verdict: &Verdict) -> String {
    let observed = match &verdict.observed {
        Known::Value { value } => format!("observed {value}"),
        Known::None => "the run has nothing to compare".to_owned(),
        Known::NotYet => "the run hasn't got that far".to_owned(),
        Known::Unavailable { reason } => format!("no longer recorded: {reason}"),
        Known::Redacted { reason } => format!("redacted: {reason}"),
        Known::Unsupported { reason } => format!("not recorded: {reason}"),
        Known::Unknown { reason } => format!("unknown: {reason}"),
    };
    let compared: Vec<String> = verdict
        .compared
        .iter()
        .map(|record| {
            let name = record.entry_id.as_deref().unwrap_or("the run");
            let from = match (record.provenance.source, &record.provenance.table) {
                (Source::Fixture, _) => "fixture",
                (_, Some(table)) => table.as_str(),
                (Source::WorkflowStore, None) => "workflow store",
                (Source::Derived, None) => "derived",
                (Source::RuntimeApi, None) => "laravel::workflow::find",
                (Source::Observation, None) => "observed by Spinto",
                (Source::QueueStore, None) => "queue tables",
            };
            match &record.provenance.key {
                Some(key) => format!("{name} ({from}: {key})"),
                None => format!("{name} ({from})"),
            }
        })
        .collect();

    if compared.is_empty() {
        format!("Expected {}; {observed}.", verdict.expected)
    } else {
        format!(
            "Expected {}; {observed}. Compared {}.",
            verdict.expected,
            compared.join(", ")
        )
    }
}

/// The behaviors the provider was given, as the container holds them.
struct Declared(Vec<Behavior>);

pub(crate) fn register(app: &mut Registrar, behaviors: &[Behavior]) {
    app.instance(Declared(behaviors.to_vec()));
}

/// The behaviors the provider was given.
pub(crate) async fn declared() -> laravel::Result<Vec<Behavior>> {
    Ok(laravel::resolve::<Declared>().await?.0.clone())
}

/// The run, with the declared behaviors' checks added to its evidence. The run page and the MCP
/// `inspect_workflow_run` tool both call this, so they show the same results.
pub(crate) async fn checked(mut detail: RunDetail) -> laravel::Result<RunDetail> {
    let declared = laravel::resolve::<Declared>().await?;
    let checks = evaluate(&declared.0, &detail);
    detail.facts.behavior = crate::workflows::facts::behavior(&checks);
    detail.evidence.extend(checks);

    Ok(detail)
}
