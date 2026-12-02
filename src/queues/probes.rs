//! Asks the queue drivers for their counts, so that one that's down holds up nothing but its own row.
//!
//! One read asks its drivers together and waits [`SIZES_TIMEOUT_SECONDS`] for all of them, however
//! many are down. The last answers stay in this process, in the application's container: a second
//! reader joins a question already being asked, an answer is reused for a second, and a driver that
//! failed is left alone for a while before Spinto asks it again.

use std::collections::BTreeMap;
use std::future::poll_fn;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Poll, Waker};
use std::time::{Duration, Instant};

use laravel::container::Inject;
use laravel::queue::QueueSizes;
use laravel::task::{self, TimedOut};
use laravel::time::{Timestamp, ToSpan};

use super::rows::QueueTarget;
use crate::contracts::queues::ProbeReason;
use crate::workflows::redaction::redact_text;

/// How long one read waits for every driver together, and the longest Spinto lets one question run
/// before it cancels it.
pub const SIZES_TIMEOUT_SECONDS: i64 = 2;

/// What a read waits beyond that, so that a question asked as the read started settles first.
const GRACE: Duration = Duration::from_millis(100);

/// How many drivers one read asks at once. With more connections than this, and this many down, the
/// rest are asked on the next read.
pub const MAX_ASKED_AT_ONCE: usize = 16;

/// How long an answer is reused, so that any number of open pages ask a driver at most once a second.
pub const FRESH_FOR: Duration = Duration::from_secs(1);

/// The pause after a driver's first failure. It doubles with each failure in a row, up to
/// [`LONGEST_PAUSE`].
pub const FIRST_PAUSE: Duration = Duration::from_secs(5);

pub const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// How long a read waits for a driver whose last question failed. It's asked again all the same, and
/// the next read has the answer, so a driver that stays down holds up one read and not one a minute.
const PATIENCE_AFTER_A_FAILURE: Duration = Duration::from_millis(250);

/// The most queues Spinto remembers answers for. An MCP client may name any queue. While this many
/// are being asked at the same moment, another one isn't asked.
const MAX_REMEMBERED: usize = 256;

/// What Spinto remembers of asking one queue's driver.
#[derive(Debug, Clone, Default)]
pub struct Asked {
    pub asked_at: Option<Timestamp>,
    pub answered_at: Option<Timestamp>,
    /// The driver's last answer, and when it came. `None` inside it when the driver doesn't count.
    pub success: Option<(Timestamp, Option<QueueSizes>)>,
    /// Why the last question failed. `None` when it was answered, or none was asked.
    pub failure: Option<ProbeReason>,
    /// Whether the answer is recent enough to call current.
    pub fresh: bool,
}

#[derive(Default)]
struct Remembered {
    asked: Asked,
    failures: u32,
    /// When Spinto may ask again.
    next: Option<Instant>,
    question: Option<Arc<Question>>,
}

/// The drivers' last answers, one for each application.
#[derive(Default)]
pub(crate) struct Probes(Mutex<BTreeMap<(String, String), Remembered>>);

impl Probes {
    /// What Spinto remembers of a queue, without asking anything.
    pub(crate) fn remembered(&self, target: &QueueTarget) -> Asked {
        self.lock()
            .get(&key(target))
            .map(Remembered::now)
            .unwrap_or_default()
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<(String, String), Remembered>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The question to wait for: one already being asked, a new one, or none while the last answer
    /// is fresh or the driver is being left alone. The `sync` and `discard` drivers keep no jobs, so
    /// there's nothing to ask.
    fn question(self: &Arc<Self>, target: &QueueTarget) -> Option<Arc<Question>> {
        if matches!(target.driver.as_str(), "sync" | "discard") {
            return None;
        }
        let mut entries = self.lock();
        if !entries.contains_key(&key(target)) && entries.len() >= MAX_REMEMBERED {
            forget_oldest(&mut entries);
            if entries.len() >= MAX_REMEMBERED {
                return None;
            }
        }
        let entry = entries.entry(key(target)).or_default();
        if entry.question.is_some() {
            return entry.question.clone();
        }
        if entry.next.is_some_and(|next| Instant::now() < next) {
            return None;
        }

        let question = Arc::new(Question::default());
        entry.question = Some(Arc::clone(&question));
        entry.asked.asked_at = Some(laravel::now().timestamp());
        let asking = Asking {
            probes: Arc::clone(self),
            target: target.clone(),
            question: Arc::clone(&question),
        };
        task::spawn(asking.ask());

        Some(question)
    }

    fn settle(&self, target: &QueueTarget, answer: Result<Option<QueueSizes>, ProbeReason>) {
        let mut entries = self.lock();
        let Some(entry) = entries.get_mut(&key(target)) else {
            return;
        };
        let now = crate::observations::now();
        entry.question = None;
        entry.asked.answered_at = (answer != Err(ProbeReason::TimedOut)).then_some(now);
        match answer {
            Ok(sizes) => {
                entry.asked.success = Some((now, sizes));
                entry.asked.failure = None;
                entry.failures = 0;
                entry.next = Some(Instant::now() + FRESH_FOR);
            }
            Err(reason) => {
                entry.asked.failure = Some(reason);
                entry.failures += 1;
                entry.next = Some(Instant::now() + pause(entry.failures));
            }
        }
    }
}

/// Ask every target's driver at once, and return what each answered within the read's deadline. A
/// driver that didn't has its last answer, or the reason it has none.
pub(crate) async fn ask(probes: &Arc<Probes>, targets: &[QueueTarget]) -> Vec<Asked> {
    let deadline =
        Instant::now() + Duration::from_secs(SIZES_TIMEOUT_SECONDS.unsigned_abs()) + GRACE;

    let asked = task::map(targets, MAX_ASKED_AT_ONCE, async |target| {
        let mut left = deadline.saturating_duration_since(Instant::now());
        if probes.remembered(target).failure.is_some() {
            left = left.min(PATIENCE_AFTER_A_FAILURE);
        }
        let mut settled = !left.is_zero();
        if settled && let Some(question) = probes.question(target) {
            let left = i64::try_from(left.as_millis()).unwrap_or(0);
            settled = task::timeout(left.milliseconds(), question.settled())
                .await
                .is_ok();
        }

        let mut asked = probes.remembered(target);
        if !settled && !asked.fresh {
            asked.failure = asked.failure.or(Some(ProbeReason::OutOfTime));
        }
        Ok::<_, std::convert::Infallible>(asked)
    });

    match asked.await {
        Ok(asked) => asked,
        Err(never) => match never {},
    }
}

/// The application's probes. Without Spinto's provider there's nowhere to keep them, so each read
/// starts with none.
pub(crate) async fn of_application() -> Arc<Probes> {
    laravel::resolve::<Arc<Probes>>()
        .await
        .map(|probes: Inject<Arc<Probes>>| Arc::clone(&probes))
        .unwrap_or_default()
}

/// How long Spinto leaves a driver alone after `failures` failures in a row.
#[must_use]
pub fn pause(failures: u32) -> Duration {
    FIRST_PAUSE
        .saturating_mul(2_u32.saturating_pow(failures.saturating_sub(1)))
        .min(LONGEST_PAUSE)
}

impl Remembered {
    fn now(&self) -> Asked {
        Asked {
            fresh: self.asked.failure.is_none()
                && self.asked.success.is_some()
                && self.next.is_some_and(|next| Instant::now() <= next),
            ..self.asked.clone()
        }
    }
}

fn key(target: &QueueTarget) -> (String, String) {
    (target.connection.clone(), target.queue.clone())
}

fn forget_oldest(entries: &mut BTreeMap<(String, String), Remembered>) {
    let oldest = entries
        .iter()
        .filter(|(_, entry)| entry.question.is_none())
        .min_by_key(|(_, entry)| entry.asked.asked_at)
        .map(|(key, _)| key.clone());
    if let Some(oldest) = oldest {
        entries.remove(&oldest);
    }
}

/// A question being asked. It runs as its own task, so a visitor who leaves doesn't cancel it for
/// the others, and it always settles: dropping it unanswered, as a panic or a shutdown does, counts
/// as a failure.
struct Asking {
    probes: Arc<Probes>,
    target: QueueTarget,
    question: Arc<Question>,
}

impl Asking {
    async fn ask(self) {
        let QueueTarget {
            connection,
            queue,
            driver,
            ..
        } = &self.target;
        let answer = task::timeout(
            SIZES_TIMEOUT_SECONDS.seconds(),
            laravel::queue::manager().sizes(connection, queue),
        )
        .await
        .and_then(|answer| answer);
        let answer = answer.map_err(|error| {
            let text = format!("{error:#}");
            let reason = if error.is::<TimedOut>() {
                ProbeReason::TimedOut
            } else if text.contains("queue driver needs the") {
                ProbeReason::NotCompiled
            } else {
                ProbeReason::Failed
            };
            if reason != ProbeReason::NotCompiled {
                tracing::warn!(
                    connection,
                    queue,
                    driver,
                    error = %redact_text(&text),
                    "Spinto couldn't count the jobs on a queue. It shows the driver's last counts, or none."
                );
            }
            reason
        });

        self.probes.settle(&self.target, answer);
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        let unanswered = self
            .probes
            .lock()
            .get(&key(&self.target))
            .and_then(|entry| entry.question.as_ref())
            .is_some_and(|question| Arc::ptr_eq(question, &self.question));
        if unanswered {
            self.probes.settle(&self.target, Err(ProbeReason::Failed));
        }
        self.question.settle();
    }
}

/// Lets any number of readers wait for one question to settle.
#[derive(Default)]
struct Question(Mutex<(bool, Vec<Waker>)>);

impl Question {
    fn settle(&self) {
        let waiting = {
            let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            state.0 = true;
            std::mem::take(&mut state.1)
        };
        waiting.into_iter().for_each(Waker::wake);
    }

    async fn settled(&self) {
        poll_fn(|context| {
            let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if state.0 {
                return Poll::Ready(());
            }
            if !state.1.iter().any(|waker| waker.will_wake(context.waker())) {
                state.1.push(context.waker().clone());
            }
            Poll::Pending
        })
        .await;
    }
}
