//! The concise text that goes with each tool's structured result: what an agent reads first. It
//! names every ID it mentions, says "not recorded" where the runtime keeps nothing, and never
//! carries a payload.

use std::fmt::{Display, Write};

use laravel::time::Timestamp;
use serde::Serialize;

use super::search::SearchOutcome;
use super::tools::Include;
use crate::contracts::evidence::{Completeness, ReadBound, RunFacts};
use crate::contracts::{
    Capabilities, CheckOutcome, Entry, EntryStatus, ErrorRecord, Known, Overview, Paginated,
    Payload, RunDetail, RunSummary, WaitEnd, WorkflowDefinition,
};

/// One line for each read a limit cut, so a shortened list or number never reads as the whole.
pub fn bounds(text: &mut String, bounds: &[ReadBound]) {
    for bound in bounds {
        if let Some(reason) = &bound.reason {
            let _ = write!(text, "\nNot complete. {}: {reason}", bound.label);
        }
    }
}

/// The run's independent facts, one line each.
fn facts(text: &mut String, facts: &RunFacts) {
    let _ = writeln!(text, "Facts, none standing in for another:");
    let _ = writeln!(
        text,
        "- execution: {} ({})",
        facts.execution.status_raw,
        word(&facts.execution.activity)
    );
    let _ = writeln!(text, "- evidence: {}", word(&facts.evidence.completeness));
    for gap in &facts.evidence.gaps {
        let _ = writeln!(
            text,
            "  - {} ({}): {}",
            word(&gap.kind),
            word(&gap.completeness),
            gap.detail
        );
    }
    if let Some(cursor) = facts
        .evidence
        .bounds
        .iter()
        .find(|bound| bound.id == "journal")
        .and_then(|bound| bound.next_cursor.as_deref())
    {
        let _ = writeln!(text, "  - Earlier entries: pass journal_cursor `{cursor}`.");
    }
    let observation = &facts.observation;
    let _ = writeln!(
        text,
        "- observation: {}, {}. {}",
        word(&observation.availability),
        // Complete can't rule out a process that never loaded Spinto, so it isn't called that.
        match observation.completeness {
            Completeness::Complete => "no known gaps".to_owned(),
            other => word(&other),
        },
        observation.detail
    );
    let _ = writeln!(
        text,
        "- reconciliation: {}. {}",
        word(&facts.reconciliation.outcome),
        facts.reconciliation.detail
    );
    let _ = writeln!(
        text,
        "- snapshot: {}, read {} to {}. {}",
        word(&facts.snapshot.consistency),
        facts.snapshot.read_started_at,
        facts.snapshot.read_finished_at,
        facts.snapshot.detail
    );
    let _ = writeln!(
        text,
        "- behavior: {}. {}",
        word(&facts.behavior.outcome),
        facts.behavior.detail
    );
}

pub fn capabilities(capabilities: &Capabilities) -> String {
    let mut text = String::new();
    let store = &capabilities.store;

    let _ = writeln!(
        text,
        "Store `{}` ({} driver, connection {}). Contract {}.",
        store.name,
        store.driver,
        store.connection.as_deref().unwrap_or("default"),
        capabilities.contract_version,
    );
    let _ = writeln!(text, "Listing runs: {}.", known(&capabilities.listing));
    let _ = writeln!(text, "Step outputs: {}.", known(&capabilities.step_outputs));
    let _ = writeln!(
        text,
        "Attempt history: {} (a try count and the last error per step; no per-attempt records).",
        capabilities.attempt_history,
    );
    let _ = writeln!(
        text,
        "Payload policy: {}. Read-only: {}.",
        capabilities.payloads, capabilities.read_only
    );
    let _ = write!(text, "Schema check: {}", word(&capabilities.schema.outcome));

    if !capabilities.schema.missing.is_empty() {
        let _ = write!(text, ", missing {}", capabilities.schema.missing.join(", "));
    }

    let _ = write!(text, ". {}", capabilities.schema.detail);
    let _ = write!(
        text,
        "\n{}",
        super::tools::queues::capabilities_text(&capabilities.queues)
    );

    text
}

pub fn overview(overview: &Overview) -> String {
    let mut text = String::new();

    if overview.range == "all" {
        let _ = writeln!(
            text,
            "Runs created at any time: {}.",
            counts(&overview.created_by_status)
        );
    } else {
        let _ = writeln!(
            text,
            "Runs created in the last {} (since {}): {}.",
            overview.range,
            known_time(&overview.since),
            counts(&overview.created_by_status),
        );
    }
    let _ = writeln!(
        text,
        "Unfinished right now: {}.",
        counts(&overview.active_by_activity)
    );
    let _ = writeln!(
        text,
        "Steps with more than one try: {}.",
        overview.retried_steps
    );

    let durations = &overview.durations;
    let sampled = overview.bounds.iter().any(|bound| bound.id == "durations");
    let _ = writeln!(
        text,
        "Durations of {}{}: p50 {}, p95 {}, max {}.",
        if sampled { "the newest " } else { "" },
        plural(durations.count, "finished run", "finished runs"),
        known_ms(&durations.p50_ms),
        known_ms(&durations.p95_ms),
        known_ms(&durations.max_ms),
    );

    if !overview.recent_failures.is_empty() {
        let _ = writeln!(text, "Recent failures:");

        for run in &overview.recent_failures {
            let _ = writeln!(text, "- {}", summary_line(run));
        }
    }

    if !overview.workflows.is_empty() {
        let _ = writeln!(text, "By workflow:");

        for workflow in &overview.workflows {
            let _ = writeln!(
                text,
                "- {}: {}",
                workflow.workflow,
                counts(&workflow.by_status)
            );
        }
    }

    let mut text = text.trim_end().to_owned();
    bounds(&mut text, &overview.bounds);

    text
}

pub fn page(title: &str, page: &Paginated<RunSummary>) -> String {
    let mut text = String::new();

    match &page.total {
        Known::Value { value } => {
            let _ = writeln!(
                text,
                "{title}: {} of {value} shown, newest first.",
                page.items.len()
            );
        }
        other => {
            // Past the reader's count cap the total is a reason, not a number.
            let _ = writeln!(
                text,
                "{title}: {} shown, newest first. Total: {}.",
                page.items.len(),
                known(other)
            );
        }
    }

    for run in &page.items {
        let _ = writeln!(text, "- {}", summary_line(run));
    }

    match &page.next_cursor {
        Some(cursor) => {
            let _ = write!(text, "More runs: pass cursor `{cursor}`.");
        }
        None => {
            let _ = write!(text, "No more runs.");
        }
    }
    bounds(&mut text, &page.bounds);

    text
}

/// A page of one run's journal, newest first.
pub fn journal(run: &str, page: &Paginated<Entry>) -> String {
    let mut text = format!(
        "Run {run}: {} of its {} entries, newest first.\n",
        page.items.len(),
        known(&page.total)
    );
    for entry in &page.items {
        let _ = writeln!(text, "- {}", entry_line(entry));
    }
    match &page.next_cursor {
        Some(cursor) => {
            let _ = write!(text, "Earlier entries: pass journal_cursor `{cursor}`.");
        }
        None => text.push_str("These reach the run's first entry."),
    }

    text
}

pub fn workflows(definitions: &[WorkflowDefinition], cut: &[ReadBound]) -> String {
    if definitions.is_empty() {
        return "No workflow runs are in the store yet.".into();
    }

    let mut text = format!(
        "{} seen in the store:\n",
        plural(definitions.len() as u64, "workflow", "workflows")
    );

    for definition in definitions {
        let _ = writeln!(
            text,
            "- {}: {} ({}), last seen {}. Observed entries: {}.",
            definition.name,
            plural(definition.runs, "run", "runs"),
            counts(&definition.by_status),
            known_time(&definition.last_seen),
            if definition.observed_entries.is_empty() {
                "none".into()
            } else {
                definition.observed_entries.join(" → ")
            },
        );
    }

    let mut text = text.trim_end().to_owned();
    bounds(&mut text, cut);

    text
}

pub fn run(detail: &RunDetail, include: &[Include]) -> String {
    let mut text = String::new();
    let run = &detail.run;

    let _ = writeln!(text, "{}", summary_line(run));
    let mut times = vec![format!("Created {}", time(&run.created_at))];

    match &run.finished_at {
        Known::Value { value } => times.push(format!("finished {}", time(value))),
        Known::NotYet | Known::None => {}
        other => times.push(format!("finished {}", known_time(other))),
    }

    if let Some(wake) = run.wake_at.as_value().filter(|_| !run.status.has_ended()) {
        times.push(format!("wakes {}", time(wake)));
    }

    times.push(format!("last activity {}", time(&run.last_activity_at)));
    let _ = writeln!(text, "{}.", times.join(", "));

    if let Some(error) = detail.error.as_value() {
        let _ = writeln!(text, "Error: {}", error.first_line);
    }

    if !run.attributes.is_empty() {
        let attributes: Vec<String> = run
            .attributes
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let _ = writeln!(text, "Attributes: {}.", attributes.join(", "));
    }

    if run.purged {
        let _ = writeln!(
            text,
            "Purged: the runtime removed this run's payloads when it ended."
        );
    }

    if include.contains(&Include::Entries) {
        let _ = writeln!(
            text,
            "Journal ({}, in the order the run first reached them):",
            match detail.entries.first() {
                Some(first) if first.index > 0 => format!(
                    "the newest {}; {} before them not read",
                    plural(detail.entries.len() as u64, "entry", "entries"),
                    first.index
                ),
                _ => plural(detail.entries.len() as u64, "entry", "entries"),
            }
        );

        for entry in &detail.entries {
            let _ = writeln!(text, "- {}", entry_line(entry));
        }

        if !run.status.has_ended() {
            let _ = writeln!(
                text,
                "A step that is running right now has no journal row until its try ends."
            );
        }
    }

    for wait in &detail.waits {
        let _ = writeln!(
            text,
            "Wait `{}`: {} since {}, times out {}.",
            wait.token,
            word(&wait.state),
            known_time(&wait.since),
            known_time(&wait.timeout_at),
        );
    }

    facts(&mut text, &detail.facts);

    let checks: Vec<String> = detail
        .evidence
        .iter()
        .map(|check| format!("{} {}", check.id, word(&check.outcome)))
        .collect();

    if !checks.is_empty() {
        let _ = writeln!(text, "Evidence: {}.", checks.join(", "));
    }

    // A check that didn't pass says why, so an agent reading only the text can act on it.
    for check in detail
        .evidence
        .iter()
        .filter(|check| check.outcome != CheckOutcome::Pass)
    {
        let _ = writeln!(
            text,
            "- {} ({}): {}",
            check.label,
            word(&check.outcome),
            check.detail
        );
    }

    if include.contains(&Include::Payloads) {
        let mut parts = vec![
            format!("input {}", payload(&detail.input)),
            format!("output {}", payload(&detail.output)),
        ];

        for entry in &detail.entries {
            if let Known::Value { value } = &entry.output
                && !value.redacted_paths.is_empty()
            {
                parts.push(format!("{} output {}", entry.id, payload(&entry.output)));
            }
        }

        let _ = writeln!(
            text,
            "Payloads (values in the structured result): {}.",
            parts.join("; ")
        );
    }

    let missing: Vec<&str> = [
        (Include::Payloads, "payloads"),
        (Include::Timeline, "timeline"),
        (Include::Graph, "graph"),
        (Include::Entries, "entries"),
    ]
    .into_iter()
    .filter(|(part, _)| !include.contains(part))
    .map(|(_, name)| name)
    .collect();

    if !missing.is_empty() {
        let _ = write!(
            text,
            "Not included: {} (add them to `include`).",
            missing.join(", ")
        );
    }

    text.trim_end().to_owned()
}

pub fn entry(detail: &RunDetail, entry: &Entry) -> String {
    let mut text = format!(
        "Run {} ({}), entry {}\n",
        detail.run.id,
        detail.run.workflow,
        entry_line(entry)
    );
    for gap in &detail.facts.evidence.gaps {
        let _ = writeln!(text, "Evidence {}: {}", word(&gap.completeness), gap.detail);
    }

    let mut times = vec![format!("First reached {}", time(&entry.started_at))];

    match &entry.finished_at {
        Known::Value { value } => times.push(format!("finished {}", time(value))),
        other => {
            if !matches!(other, Known::NotYet | Known::None) {
                times.push(format!("finished {}", known_time(other)));
            }

            if let Some(wake) = entry.wake_at.as_value() {
                times.push(format!("wakes {}", time(wake)));
            }
        }
    }

    let _ = writeln!(text, "{}.", times.join(", "));

    if let Some(error) = entry.error.as_value() {
        let _ = writeln!(text, "Last error: {}", error.message);
    }

    if !entry
        .attempts
        .iter()
        .any(|attempt| attempt.source == crate::contracts::Source::Observation)
    {
        let _ = write!(
            text,
            "Tries recorded: {}. Spinto has no observation of this entry's tries, so only the store's count and latest error are known: earlier tries' errors and times, and a try a stopped worker cut short, aren't.",
            entry.tries,
        );

        return text;
    }

    let _ = writeln!(
        text,
        "Tries recorded: {}. With Spinto's observations, including tries a stopped worker cut short:",
        entry.tries,
    );
    for attempt in &entry.attempts {
        let error = match &attempt.error {
            Known::Value { value } => format!(": {}", value.first_line),
            Known::None => String::new(),
            other => format!(": error {}", known(&strip(other))),
        };
        let _ = writeln!(
            text,
            "- try {} {} ({}), finished {}{error}",
            attempt.number,
            word(&attempt.outcome),
            word(&attempt.source),
            known_time(&attempt.finished_at),
        );
    }

    text.trim_end().to_owned()
}

pub fn search(outcome: &SearchOutcome) -> String {
    let mut text = format!(
        "{} for `{}` (read {}, {}, {}; {}).\n",
        plural(outcome.matches.len() as u64, "match", "matches"),
        outcome.query,
        plural(outcome.scanned.workflows as u64, "workflow", "workflows"),
        plural(
            outcome.scanned.run_summaries as u64,
            "run summary",
            "run summaries"
        ),
        plural(outcome.scanned.run_journals as u64, "journal", "journals"),
        if outcome.complete {
            "every run covered"
        } else {
            "newest runs only"
        },
    );

    for found in &outcome.matches {
        let _ = write!(text, "- {} `{}`", found.field, found.value);

        if let Some(run) = &found.run {
            let _ = write!(text, " in run {}", summary_line(run));
        } else if let Some(workflow) = &found.workflow {
            let _ = write!(text, " in workflow {workflow}");
        }

        let _ = writeln!(text);
    }

    let mut text = text.trim_end().to_owned();
    bounds(&mut text, &outcome.bounds);

    text
}

/// One run on one line: ID, workflow, status and activity, where it stands, and its failure.
pub fn summary_line(run: &RunSummary) -> String {
    let mut line = format!(
        "{} {} {} ({}), {}{}",
        run.id,
        run.workflow,
        run.status_raw,
        word(&run.activity),
        duration(run.duration_ms),
        if run.duration_is_final { "" } else { " so far" },
    );

    if let Some(entry) = run.current_entry.as_value() {
        let _ = write!(line, ", at {} ({})", entry.id, word(&entry.status));
    }

    if let Some(tries) = run.tries.as_value().filter(|tries| **tries > 0) {
        let _ = write!(line, ", {}", plural(u64::from(*tries), "try", "tries"));
    }

    if !run.waiting_for.is_empty() {
        let _ = write!(line, ", waiting for {}", run.waiting_for.join(", "));
    }

    if let Some(failure) = run.failure.as_value() {
        let _ = write!(line, ", error: {}", failure.first_line);
    }

    line
}

fn entry_line(entry: &Entry) -> String {
    // The store's word, except where Spinto knows more: an entry the run left pending is abandoned.
    let status = match entry.status {
        EntryStatus::Abandoned => word(&entry.status),
        _ => entry.status_raw.clone(),
    };
    let mut line = format!("#{} {} {status}", entry.index, entry.id);

    if entry.tries > 0 {
        let _ = write!(line, ", {}", plural(u64::from(entry.tries), "try", "tries"));
    }

    if let Some(ms) = entry.duration_ms.as_value() {
        let _ = write!(line, ", took {}", duration(*ms));
    }

    if let Some(wake) = entry
        .wake_at
        .as_value()
        .filter(|_| entry.finished_at.as_value().is_none())
    {
        let _ = write!(line, ", wakes {}", time(wake));
    }

    match &entry.ended_by {
        Known::Value {
            value: WaitEnd::TimedOut,
        } => line.push_str(", timed out"),
        ended @ (Known::Unavailable { .. } | Known::Unknown { .. }) => {
            let _ = write!(line, ", resumed or timed out: {}", known(&strip(ended)));
        }
        _ => {}
    }

    if let Some(ErrorRecord { first_line, .. }) = entry.error.as_value() {
        let _ = write!(line, ", last error: {first_line}");
    }

    line
}

/// What a payload holds, never its values: which paths the policy redacted, or why there is none.
fn payload(value: &Payload) -> String {
    match value {
        Known::Value { value } if value.redacted_paths.is_empty() => {
            format!(
                "shown, nothing redacted{}",
                if value.truncated { ", truncated" } else { "" }
            )
        }
        Known::Value { value } => format!(
            "shown with {} redacted{}",
            value.redacted_paths.join(", "),
            if value.truncated { ", truncated" } else { "" }
        ),
        other => known(&strip(other)),
    }
}

/// A contract enum as the JSON spells it, such as `awaitingResume`, so the text and the
/// structured result use the same words.
fn word<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(word)) => word,
        Ok(other) => other.to_string(),
        Err(_) => "unknown".into(),
    }
}

fn plural(count: u64, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

fn counts(counts: &std::collections::BTreeMap<String, u64>) -> String {
    if counts.is_empty() {
        return "none".into();
    }

    counts
        .iter()
        .map(|(name, count)| format!("{name} {count}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A known value as a word, so "the runtime doesn't record this" never reads as "nothing".
pub fn known<T: Display>(value: &Known<T>) -> String {
    match value {
        Known::Value { value } => value.to_string(),
        Known::None => "none".into(),
        Known::NotYet => "not yet".into(),
        Known::Unavailable { reason } => format!("unavailable ({reason})"),
        Known::Redacted { reason } => format!("redacted ({reason})"),
        Known::Unsupported { reason } => format!("not recorded ({reason})"),
        Known::Unknown { reason } => format!("unknown ({reason})"),
    }
}

fn known_time(value: &Known<Timestamp>) -> String {
    match value {
        Known::Value { value } => time(value),
        other => known(&strip(other)),
    }
}

fn known_ms(value: &Known<i64>) -> String {
    match value {
        Known::Value { value } => duration(*value),
        other => known(&strip(other)),
    }
}

/// The same absence, without a value type, for [`known`].
fn strip<T>(value: &Known<T>) -> Known<String> {
    match value {
        Known::Value { .. } | Known::None => Known::None,
        Known::NotYet => Known::NotYet,
        Known::Unavailable { reason } => Known::unavailable(reason.clone()),
        Known::Redacted { reason } => Known::redacted(reason.clone()),
        Known::Unsupported { reason } => Known::unsupported(reason.clone()),
        Known::Unknown { reason } => Known::unknown(reason.clone()),
    }
}

fn time(timestamp: &Timestamp) -> String {
    timestamp.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Milliseconds the way people read them: `850ms`, `12.4s`, `3m 05s`, `2h 10m`, `3d 4h`.
pub fn duration(ms: i64) -> String {
    let ms = ms.max(0);
    let seconds = ms / 1000;

    match seconds {
        0 => format!("{ms}ms"),
        1..60 => format!("{:.1}s", ms as f64 / 1000.0),
        60..3600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        3600..86_400 => format!("{}h {:02}m", seconds / 3600, seconds % 3600 / 60),
        _ => format!("{}d {}h", seconds / 86_400, seconds % 86_400 / 3600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_like_people_write_them() {
        assert_eq!(duration(850), "850ms");
        assert_eq!(duration(12_400), "12.4s");
        assert_eq!(duration(185_000), "3m 05s");
        assert_eq!(duration(7_800_000), "2h 10m");
        assert_eq!(duration(273_600_000), "3d 4h");
        assert_eq!(duration(-5), "0ms");
    }

    #[test]
    fn unrecorded_values_never_read_as_empty() {
        assert_eq!(
            known(&Known::<u32>::unsupported("per-attempt history")),
            "not recorded (per-attempt history)"
        );
        assert_eq!(known(&Known::<u32>::NotYet), "not yet");
        assert_eq!(known(&Known::value(3)), "3");
        assert_eq!(known_ms(&Known::NotYet), "not yet");
    }

    #[test]
    fn a_payload_is_described_by_its_redacted_paths_never_its_values() {
        let payload = Known::value(crate::contracts::RedactedJson {
            json: serde_json::json!({ "account_id": "acct_000001", "api_key": "[redacted]" }),
            redacted_paths: vec!["/api_key".into()],
            truncated: false,
            bytes: 72,
        });

        assert_eq!(super::payload(&payload), "shown with /api_key redacted");
        assert!(!super::payload(&payload).contains("acct_000001"));
        assert_eq!(
            super::payload(&Known::unavailable("the run was purged")),
            "unavailable (the run was purged)"
        );
    }

    /// An entry the run left pending when it ended reads as abandoned, with no wake-up time.
    #[test]
    fn an_abandoned_entry_reads_as_abandoned() {
        let detail: RunDetail = fixture("run-detail.waiting.json");
        let mut wait = detail
            .entries
            .iter()
            .find(|entry| entry.status == EntryStatus::Pending)
            .expect("the fixture waits")
            .clone();
        assert!(entry_line(&wait).contains(", wakes "));

        wait.status = EntryStatus::Abandoned;
        wait.wake_at = Known::None;
        wait.finished_at = Known::None;
        wait.duration_ms = Known::value(617_000);
        let line = entry_line(&wait);

        assert!(line.contains(" abandoned, took 10m 17s"), "{line}");
        assert!(
            !line.contains("pending") && !line.contains("wakes"),
            "{line}"
        );
        assert!(!entry(&detail, &wait).contains("wakes"));
    }

    #[test]
    fn enums_read_as_the_json_spells_them() {
        assert_eq!(word(&crate::contracts::EntryStatus::Completed), "completed");
        assert_eq!(plural(1, "try", "tries"), "1 try");
        assert_eq!(plural(2, "try", "tries"), "2 tries");
    }

    /// Records from real runs, as the reader returned them.
    fn fixture<T: serde::de::DeserializeOwned>(name: &str) -> T {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        let json = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{path} exists"));

        serde_json::from_str(&json).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    const SECRETS: [&str; 2] = ["tok_live_demo_", "sk_test_demo_"];

    #[test]
    fn a_failed_run_reads_with_its_error_and_without_its_secrets() {
        let detail: RunDetail = fixture("run-detail.failed.json");
        let everything = [
            Include::Entries,
            Include::Payloads,
            Include::Timeline,
            Include::Graph,
        ];
        let text = run(&detail, &everything);

        assert!(text.starts_with(&detail.run.id));
        assert!(text.contains("failed (finished)"));
        let error = detail
            .error
            .as_value()
            .expect("the fixture failed with an error");
        assert!(text.contains(&format!("Error: {}", error.first_line)));
        assert!(text.contains("Payloads (values in the structured result)"));

        for secret in SECRETS {
            assert!(!text.contains(secret), "the text shows {secret}");
        }
    }

    /// Without observations the text says what the store can't tell; with them it lists each try
    /// and where it came from.
    #[test]
    fn an_entrys_tries_read_from_observations_when_spinto_has_them() {
        let detail: RunDetail = fixture("run-detail.retrying.json");
        let mut entry = detail
            .entries
            .iter()
            .find(|entry| entry.id == "step:provision workspace")
            .expect("the fixture retries provisioning")
            .clone();
        let mut earlier = entry.attempts[0].clone();
        earlier.number = 1;
        earlier.outcome = crate::contracts::AttemptOutcome::Failed;
        earlier.error = Known::unsupported("the runtime keeps only the latest failed try's error");
        earlier.source = crate::contracts::Source::Derived;
        entry.attempts[0].number = 2;
        entry.attempts.insert(0, earlier);
        entry.tries = 2;

        let text = super::entry(&detail, &entry);
        assert!(
            text.contains("Tries recorded: 2. Spinto has no observation of this entry's tries"),
            "{text}"
        );
        assert!(!text.contains("- try 1"), "{text}");

        for attempt in &mut entry.attempts {
            attempt.source = crate::contracts::Source::Observation;
        }
        let text = super::entry(&detail, &entry);
        assert!(
            text.contains("Tries recorded: 2. With Spinto's observations"),
            "{text}"
        );
        assert!(text.contains("- try 1 failed (observation)"), "{text}");
        assert!(
            text.contains("- try 2 failedWillRetry (observation)"),
            "{text}"
        );
        assert!(!text.contains("no observation"), "{text}");
    }

    #[test]
    fn every_fixture_renders_and_names_what_it_lists() {
        let page: Paginated<RunSummary> = fixture("runs.page.json");
        let text = super::page("Runs", &page);
        for run in &page.items {
            assert!(text.contains(&run.id));
        }

        let detail: RunDetail = fixture("run-detail.retrying.json");
        for entry in &detail.entries {
            assert!(super::entry(&detail, entry).contains(&entry.id));
        }

        let definitions: Vec<WorkflowDefinition> = fixture("workflows.json");
        assert!(workflows(&definitions, &[]).contains(&definitions[0].name));

        let overview: Overview = fixture("overview.json");
        assert!(super::overview(&overview).contains("Unfinished right now"));

        let capabilities: Capabilities = fixture("capabilities.json");
        assert!(super::capabilities(&capabilities).contains("tryCountAndLastError"));
    }

    #[test]
    fn a_total_past_the_count_cap_reads_as_the_readers_reason() {
        let mut page: Paginated<RunSummary> = fixture("runs.page.json");
        page.total = Known::unknown("more than 10000 runs match; Spinto stops counting there");

        assert!(
            super::page("Runs", &page).contains(
                "Total: unknown (more than 10000 runs match; Spinto stops counting there)."
            )
        );
    }
}
