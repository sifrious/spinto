//! Asks the queue drivers for their counts, so that one that's down holds up nothing but its own row.
//!
//! One read asks its drivers together and waits [`SIZES_TIMEOUT_SECONDS`] for all of them, however
//! many are down. The last answers stay in this process, in the application's container: a second
//! reader joins a question already being asked, an answer is reused for a second, and a driver that
//! failed is left alone for a while before Spinto asks it again. That pause is the connection's, so
//! naming another queue on it asks nothing new, and one question ends it.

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

/// The most queues of one connection Spinto remembers answers for, besides its own. An MCP client may
/// name any queue. While this many are being asked or hold the last counts of a driver that's down,
/// another one isn't asked.
pub const MAX_REMEMBERED: usize = 256;

/// How long a named queue keeps the last counts of a driver that's down when nobody names it.
pub const FORGOTTEN_AFTER: Duration = Duration::from_secs(300);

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
    /// When the last question settled, and when a read last named the queue.
    settled: Option<Instant>,
    named: Option<Instant>,
}

/// What Spinto remembers of a connection, whichever of its queues it asked for.
#[derive(Default)]
struct Connection {
    /// When the driver last answered, for any queue.
    answered: Option<Instant>,
    failures: u32,
    /// When the pause started, and when it ends.
    pause: Option<(Instant, Instant)>,
    /// The question that finds out whether the driver is back. No other failed or new queue is asked
    /// before it settles.
    trial: Option<Arc<Question>>,
}

type Queue = (String, String);

#[derive(Default)]
struct Memory {
    queues: BTreeMap<Queue, Remembered>,
    connections: BTreeMap<String, Connection>,
}

/// The drivers' last answers, one for each application.
#[derive(Default)]
pub(crate) struct Probes(Mutex<Memory>);

/// What a read does about one queue.
enum Turn {
    /// A question to wait for: one already being asked, or a new one.
    Wait(Arc<Question>),
    /// The connection's trial, which decides whether this queue is asked.
    After(Arc<Question>),
    /// The last answer is fresh, or the driver is being left alone.
    Rest,
    /// Spinto knows nothing of this queue, and doesn't ask for it now.
    Refuse(ProbeReason),
}

impl Probes {
    /// What Spinto remembers of a queue, without asking anything.
    pub(crate) fn remembered(&self, target: &QueueTarget) -> Asked {
        self.lock()
            .queues
            .get(&key(target))
            .map(Remembered::now)
            .unwrap_or_default()
    }

    fn lock(&self) -> MutexGuard<'_, Memory> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the last question to this queue, or to its connection, failed.
    fn failing(&self, target: &QueueTarget) -> bool {
        let memory = self.lock();
        let connection = memory.connections.get(&target.connection);
        let queue = memory.queues.get(&key(target));

        connection.is_some_and(|connection| connection.failures > 0)
            || queue.is_some_and(|queue| queue.asked.failure.is_some())
    }

    fn turn_before(self: &Arc<Self>, deadline: Instant, target: &QueueTarget) -> Turn {
        if Instant::now() >= deadline {
            return Turn::Refuse(ProbeReason::OutOfTime);
        }

        self.turn(target)
    }

    /// The `sync` and `discard` drivers keep no jobs, so there's nothing to ask.
    fn turn(self: &Arc<Self>, target: &QueueTarget) -> Turn {
        if matches!(target.driver.as_str(), "sync" | "discard") {
            return Turn::Rest;
        }
        let began = Instant::now();
        let mut memory = self.lock();
        let Memory {
            queues,
            connections,
        } = &mut *memory;
        let own = own_queue(&target.connection);
        let is_own = own.as_ref() == Some(&key(target));
        let connection = connections.entry(target.connection.clone()).or_default();
        // A connection's own queue has its own pause, and its answer is what ends the connection's.
        let paused = !is_own
            && (connection.trial.is_some()
                || connection.pause.is_some_and(|(_, ends)| began < ends));
        if !queues.contains_key(&key(target)) {
            if paused {
                return connection.rest(Turn::Refuse(ProbeReason::Paused));
            }
            if !is_own && !make_room(queues, own.as_ref(), target, connection.answered, began) {
                return Turn::Refuse(ProbeReason::NoRoom);
            }
        }
        let entry = queues.entry(key(target)).or_default();
        entry.named = Some(began);
        if let Some(question) = &entry.question {
            return Turn::Wait(Arc::clone(question));
        }
        // A queue that answered last time has its own question: another queue's failure may be about
        // that queue alone, as a name that doesn't exist is.
        if paused && entry.asked.failure.is_some() {
            return connection.rest(Turn::Rest);
        }
        if entry.next.is_some_and(|next| began < next) {
            return Turn::Rest;
        }

        let question = Arc::new(Question::default());
        entry.question = Some(Arc::clone(&question));
        if connection.failures > 0 && connection.trial.is_none() {
            connection.trial = Some(Arc::clone(&question));
        }
        entry.asked.asked_at = Some(laravel::now().timestamp());
        entry.asked.answered_at = None;
        let asking = Asking {
            probes: Arc::clone(self),
            target: target.clone(),
            question: Arc::clone(&question),
            began,
        };
        task::spawn(asking.ask());

        Turn::Wait(question)
    }

    fn settle(&self, asking: &Asking, answer: Result<Option<QueueSizes>, ProbeReason>) {
        let queue = key(&asking.target);
        let mut memory = self.lock();
        let Memory {
            queues,
            connections,
        } = &mut *memory;
        let own_is_asked = own_queue(&queue.0)
            .filter(|own| *own != queue)
            .and_then(|own| queues.get(&own))
            .is_some_and(|own| own.question.is_some());
        let connection = connections.entry(queue.0.clone()).or_default();
        connection
            .trial
            .take_if(|trial| Arc::ptr_eq(trial, &asking.question));
        connection.settle(asking.began, answer.as_ref().err().copied(), own_is_asked);
        let Some(entry) = queues.get_mut(&queue) else {
            return;
        };
        let now = crate::observations::now();
        entry.question = None;
        entry.settled = Some(Instant::now());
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
    let started = Instant::now();
    let deadline = started + Duration::from_secs(SIZES_TIMEOUT_SECONDS.unsigned_abs()) + GRACE;

    let asked = task::map(targets, MAX_ASKED_AT_ONCE, async |target| {
        let mut turn = probes.turn_before(deadline, target);
        // The whole read waits that long for trials, and a queue whose connection is back is asked.
        if let Turn::After(trial) = &turn
            && trial.settles_by(started + PATIENCE_AFTER_A_FAILURE).await
        {
            turn = probes.turn_before(deadline, target);
        }
        let missing = match turn {
            Turn::Rest => None,
            Turn::Refuse(reason) => Some(reason),
            Turn::After(_) => Some(ProbeReason::Paused),
            Turn::Wait(question) => {
                let patience = if probes.failing(target) {
                    Instant::now() + PATIENCE_AFTER_A_FAILURE
                } else {
                    deadline
                };
                let settled = question.settles_by(patience.min(deadline)).await;
                (!settled).then_some(ProbeReason::OutOfTime)
            }
        };

        let mut asked = probes.remembered(target);
        if !asked.fresh {
            asked.failure = asked.failure.or(missing);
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

    fn holds_last_counts(&self) -> bool {
        self.asked.failure.is_some() && matches!(self.asked.success, Some((_, Some(_))))
    }
}

impl Connection {
    /// What a queue does that isn't asked now: it waits for the trial, if there is one.
    fn rest(&self, otherwise: Turn) -> Turn {
        self.trial
            .as_ref()
            .map_or(otherwise, |trial| Turn::After(Arc::clone(trial)))
    }

    /// A question that failed pauses the connection, unless the driver answered another one since,
    /// or just before: then the failure is about that queue. While the connection's own queue is
    /// being asked, its answer says which it was. Questions that were asked together and fail together
    /// count once. A driver that isn't compiled in costs nothing to ask.
    fn settle(&mut self, began: Instant, failure: Option<ProbeReason>, own_is_asked: bool) {
        let now = Instant::now();
        match failure {
            None => {
                *self = Self {
                    answered: Some(now),
                    ..Self::default()
                };
            }
            Some(ProbeReason::NotCompiled) => {}
            Some(_) if own_is_asked => {}
            Some(_) => {
                let answers = self
                    .answered
                    .is_some_and(|answered| answered + FRESH_FOR >= began);
                let counted = self.pause.is_some_and(|(started, _)| began < started);
                if !answers && !counted {
                    self.failures += 1;
                    self.pause = Some((now, now + pause(self.failures)));
                }
            }
        }
    }
}

fn key(target: &QueueTarget) -> Queue {
    (target.connection.clone(), target.queue.clone())
}

/// The queue a connection is configured with.
fn own_queue(connection: &str) -> Option<Queue> {
    let config = laravel::config();
    let configured = config.queue.connections.get(connection)?;

    Some((connection.to_owned(), configured.queue().to_owned()))
}

/// Make room to remember one more named queue of a connection, and say whether there is any. The
/// connection's own queue always has room, so it takes none here and never makes way. The oldest
/// question does, but never one that's being asked. The last counts of a driver that's down go last,
/// and only when the connection has answered since or nobody has named the queue for
/// [`FORGOTTEN_AFTER`]: until then only the driver that's down could give them again.
fn make_room(
    queues: &mut BTreeMap<Queue, Remembered>,
    own: Option<&Queue>,
    new: &QueueTarget,
    answered: Option<Instant>,
    now: Instant,
) -> bool {
    if queues.len() < MAX_REMEMBERED {
        return true;
    }
    let named: Vec<(&Queue, &Remembered)> = queues
        .iter()
        .filter(|(queue, _)| queue.0 == new.connection && Some(*queue) != own)
        .collect();
    if named.len() < MAX_REMEMBERED {
        return true;
    }
    let first = named
        .into_iter()
        .filter(|(_, entry)| {
            let idle = entry
                .named
                .is_none_or(|named| now >= named + FORGOTTEN_AFTER);

            entry.question.is_none()
                && (!entry.holds_last_counts() || answered > entry.settled || idle)
        })
        .min_by_key(|(_, entry)| (entry.holds_last_counts(), entry.asked.asked_at))
        .map(|(queue, _)| queue.clone());

    first.is_some_and(|first| queues.remove(&first).is_some())
}

/// A question being asked. It runs as its own task, so a visitor who leaves doesn't cancel it for
/// the others, and it always settles: dropping it unanswered, as a panic or a shutdown does, counts
/// as a failure.
struct Asking {
    probes: Arc<Probes>,
    target: QueueTarget,
    question: Arc<Question>,
    began: Instant,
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

        self.probes.settle(&self, answer);
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        let unanswered = self
            .probes
            .lock()
            .queues
            .get(&key(&self.target))
            .and_then(|entry| entry.question.as_ref())
            .is_some_and(|question| Arc::ptr_eq(question, &self.question));
        if unanswered {
            self.probes.settle(self, Err(ProbeReason::Failed));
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

    /// Whether the question settles before `until`.
    async fn settles_by(&self, until: Instant) -> bool {
        let left = until.saturating_duration_since(Instant::now());
        let left = i64::try_from(left.as_millis()).unwrap_or(0);

        task::timeout(left.milliseconds(), self.settled())
            .await
            .is_ok()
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

#[cfg(test)]
mod tests {
    use super::*;

    fn target(queue: &str) -> QueueTarget {
        QueueTarget {
            connection: "jobs".into(),
            driver: "redis".into(),
            queue: queue.into(),
            is_default: true,
        }
    }

    /// A queue the driver counted, and then failed for, `ago` before `now`.
    fn failed(now: Instant, ago: Duration) -> Remembered {
        let mut entry = Remembered::default();
        entry.asked.success = Some((Timestamp::UNIX_EPOCH, Some(QueueSizes::default())));
        entry.asked.failure = Some(ProbeReason::Failed);
        entry.settled = now.checked_sub(ago);
        entry.named = entry.settled;
        entry
    }

    #[test]
    fn a_queue_nobody_names_keeps_its_place_for_a_while_and_one_being_asked_keeps_it() {
        let start = Instant::now();
        let now = start + Duration::from_secs(1_000);
        let own = key(&target("default"));
        let full = |ago| -> BTreeMap<Queue, Remembered> {
            (0..MAX_REMEMBERED)
                .map(|n| (key(&target(&format!("queue{n}"))), failed(now, ago)))
                .chain([(own.clone(), failed(now, ago))])
                .collect()
        };
        let makes_room = |queues: &mut BTreeMap<Queue, Remembered>, answered| {
            make_room(queues, Some(&own), &target("new"), answered, now)
        };

        // The driver has been down since, and they were named within the five minutes.
        let recent = FORGOTTEN_AFTER - Duration::from_secs(1);
        assert!(!makes_room(&mut full(recent), None));
        assert!(!makes_room(&mut full(recent), Some(start)));

        // Nobody named them for longer, or the connection has answered since.
        for (ago, answered) in [(FORGOTTEN_AFTER, None), (recent, Some(now))] {
            let mut queues = full(ago);
            assert!(makes_room(&mut queues, answered));
            assert_eq!(queues.len(), MAX_REMEMBERED);
            assert!(queues.contains_key(&own), "its own queue never makes way");
        }

        // One that's being asked has readers waiting for it.
        let mut queues = full(FORGOTTEN_AFTER);
        for entry in queues.values_mut() {
            entry.question = Some(Arc::default());
        }
        assert!(!makes_room(&mut queues, Some(now)));

        // A queue without counts makes way before one with them.
        let mut queues = full(FORGOTTEN_AFTER);
        let without = key(&target("queue200"));
        let entry = queues.get_mut(&without).unwrap();
        entry.asked.success = None;
        entry.asked.asked_at = Some(Timestamp::MAX);
        assert!(makes_room(&mut queues, None));
        assert!(!queues.contains_key(&without));
    }

    #[test]
    fn a_connections_pause_grows_and_a_driver_that_isnt_compiled_has_none() {
        let mut connection = Connection::default();
        connection.settle(Instant::now(), Some(ProbeReason::NotCompiled), false);
        assert!(connection.pause.is_none());

        let mut pauses = Vec::new();
        for _ in 0..3 {
            connection.settle(Instant::now(), Some(ProbeReason::Failed), false);
            let (started, ends) = connection.pause.expect("a pause");
            pauses.push((ends - started).as_secs());
        }
        assert_eq!(pauses, [5, 10, 20]);

        connection.settle(Instant::now(), None, false);
        assert!(connection.pause.is_none());
    }

    #[test]
    fn a_failing_connection_isnt_waited_out_and_a_read_out_of_time_asks_nothing() {
        let probes = Arc::new(Probes::default());
        assert!(!probes.failing(&target("new")));
        let failing = Connection {
            failures: 1,
            ..Connection::default()
        };
        probes.lock().connections.insert("jobs".into(), failing);
        assert!(probes.failing(&target("new")));

        let turn = probes.turn_before(Instant::now(), &target("new"));
        assert!(matches!(turn, Turn::Refuse(ProbeReason::OutOfTime)));
        assert!(probes.lock().queues.is_empty());
    }

    #[test]
    fn questions_that_fail_together_are_one_failure_of_their_connection() {
        let began = Instant::now();
        let mut connection = Connection::default();
        for _ in 0..20 {
            connection.settle(began, Some(ProbeReason::Failed), false);
        }
        assert_eq!(connection.failures, 1);

        connection.settle(Instant::now(), Some(ProbeReason::Failed), false);
        assert_eq!(connection.failures, 2);
    }

    /// The connection of [`target`], with `default` as its own queue and a driver that has no jobs.
    fn host() -> laravel::Application {
        laravel::Application::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_envs([("APP_ENV", "testing"), ("CACHE_STORE", "memory")])
            .with_config(|config, _| {
                let connection = laravel::config::queue::ConnectionConfig::Sync;
                config.queue.add_connection("jobs", connection);
            })
            .create()
    }

    #[laravel::test]
    async fn the_question_that_ends_a_pause_stays_the_one_until_it_settles() {
        host()
            .scope(async || {
                let probes = Arc::new(Probes::default());
                let trial = Arc::new(Question::default());
                let failing = Connection {
                    failures: 1,
                    trial: Some(Arc::clone(&trial)),
                    ..Connection::default()
                };
                probes.lock().connections.insert("jobs".into(), failing);
                let is_trial = |question: &Arc<Question>| {
                    let memory = probes.lock();
                    let trial = memory.connections["jobs"].trial.as_ref();
                    trial.is_some_and(|trial| Arc::ptr_eq(trial, question))
                };

                // The connection's own queue is asked beside it.
                let own = target("default");
                assert!(matches!(probes.turn(&own), Turn::Wait(_)));
                assert!(is_trial(&trial));

                // So is another queue, and its failure says nothing about the trial.
                let mut asking = Asking {
                    probes: Arc::clone(&probes),
                    target: target("emails"),
                    question: Arc::default(),
                    began: Instant::now(),
                };
                probes.settle(&asking, Err(ProbeReason::Failed));
                assert!(is_trial(&trial));

                asking.question = Arc::clone(&trial);
                probes.settle(&asking, Err(ProbeReason::Failed));
                assert!(!is_trial(&trial));
            })
            .await;
    }

    #[laravel::test]
    async fn a_queue_is_remembered_with_when_it_was_named_and_when_it_settled() {
        host()
            .scope(async || {
                let probes = Arc::new(Probes::default());
                let emails = target("emails");
                let started = Instant::now();
                let later = started + FORGOTTEN_AFTER;
                let entry = Remembered {
                    next: Some(later),
                    ..Remembered::default()
                };
                probes.lock().queues.insert(key(&emails), entry);

                // Spinto shows what it has and asks nothing, and the queue counts as named.
                assert!(matches!(probes.turn(&emails), Turn::Rest));
                let named = probes.lock().queues[&key(&emails)].named;
                assert!(named.is_some_and(|named| named >= started));

                let asking = Asking {
                    probes: Arc::clone(&probes),
                    target: emails.clone(),
                    question: Arc::default(),
                    began: started,
                };
                probes.settle(&asking, Err(ProbeReason::Failed));
                let settled = probes.lock().queues[&key(&emails)].settled;
                assert!(settled.is_some_and(|settled| settled >= started));
            })
            .await;
    }
}
