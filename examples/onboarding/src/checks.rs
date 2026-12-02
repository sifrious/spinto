//! What `customers.onboard` is expected to do, declared for Spinto. Each run's page shows these
//! results beside the run's own status, which they never change. `demo:start` builds the welcome
//! pack in 20 seconds by default, so its runs complete while the time bound fails.

use spinto::checks::{Behavior, Verdict};
use spinto::contracts::{AttemptOutcome, CheckOutcome, Entry, EntryStatus, Known, RunDetail, Source};

/// The longest the welcome pack may take to build, from its first try's start to its finish.
pub const WELCOME_PACK_LIMIT_MS: i64 = 10_000;

const WELCOME_PACK: &str = "step:build welcome pack";

pub fn behaviors() -> [Behavior; 2] {
    [
        Behavior::new(
            "customers.onboard",
            "build welcome pack finishes within 10 s",
            welcome_pack_is_quick,
        ),
        Behavior::new(
            "customers.onboard",
            "build welcome pack runs exactly once",
            welcome_pack_builds_once,
        ),
    ]
}

fn welcome_pack(run: &RunDetail) -> Option<&Entry> {
    run.entries.iter().find(|entry| entry.id == WELCOME_PACK)
}

/// The step's duration as the store records it: `finished_at - started_at`.
pub fn welcome_pack_is_quick(run: &RunDetail) -> Verdict {
    let expected = format!("at most {} s", WELCOME_PACK_LIMIT_MS / 1000);
    let Some(entry) = welcome_pack(run) else {
        return Verdict::new(CheckOutcome::NotRun, expected, Known::NotYet);
    };

    let verdict = match &entry.duration_ms {
        Known::Value { value } => {
            let outcome = if *value <= WELCOME_PACK_LIMIT_MS {
                CheckOutcome::Pass
            } else {
                CheckOutcome::Fail
            };
            Verdict::new(outcome, expected, Known::value(seconds(*value)))
        }
        Known::NotYet => Verdict::new(CheckOutcome::NotRun, expected, Known::NotYet),
        _ => Verdict::new(
            CheckOutcome::Blocked,
            expected,
            Known::unknown("the store has no finish time for the step"),
        ),
    };

    verdict.compared(entry)
}

/// Every try counts, including one a stopped worker cut short, which the runtime doesn't count
/// and only Spinto's observer records. A single try passes only when Spinto observed the step's
/// tries; otherwise an uncounted try can't be ruled out, so the check is blocked.
pub fn welcome_pack_builds_once(run: &RunDetail) -> Verdict {
    let expected = "1 try";
    let Some(entry) = welcome_pack(run) else {
        return Verdict::new(CheckOutcome::NotRun, expected, Known::NotYet);
    };

    let tries = entry.attempts.len();
    let interrupted = entry
        .attempts
        .iter()
        .filter(|attempt| attempt.outcome == AttemptOutcome::Interrupted)
        .count();
    let observed = entry
        .attempts
        .iter()
        .any(|attempt| attempt.source == Source::Observation);
    let counted = match (tries, interrupted) {
        (1, _) => "1 try".to_owned(),
        (_, 0) => format!("{tries} tries"),
        _ => format!("{tries} tries, {interrupted} cut short by a stopped worker"),
    };

    let verdict = if tries > 1 {
        Verdict::new(CheckOutcome::Fail, expected, Known::value(counted))
    } else if tries == 0 || entry.status == EntryStatus::Pending {
        Verdict::new(CheckOutcome::NotRun, expected, Known::NotYet)
    } else if observed {
        Verdict::new(CheckOutcome::Pass, expected, Known::value(counted))
    } else {
        Verdict::new(
            CheckOutcome::Blocked,
            expected,
            Known::unsupported(
                "the runtime counted 1 try, but it doesn't count a try cut short by a stopped worker, and Spinto didn't observe this step's tries",
            ),
        )
    };

    verdict.compared(entry)
}

fn seconds(ms: i64) -> String {
    format!("{:.1} s", ms as f64 / 1000.0)
}
