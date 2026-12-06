//! Asking queue drivers that are down, slow or broken (SPEC R20, R120, R121). The drivers here are
//! registered the way a package registers one, and do exactly what each test says.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use laravel::Application;
use laravel::config::queue::ConnectionConfig;
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::Request;
use laravel::queue::{Driver, QueueSizes, Reservation, ReservedJob};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use spinto::contracts::Known;
use spinto::contracts::queues::{ProbeReason, ProbeState, QueueDepth, SizeAccuracy};
use spinto::queues::{Queues, SIZES_TIMEOUT_SECONDS, probes};

const TOKEN: &str = "probe-test-token-0123456789abcdef-0123456789";

/// What an SDK's error can name. None of it may leave Spinto.
const CANARY: &str = "no credentials for arn:aws:iam::000000000000:role/canary-role at 10.0.0.7";

/// How a driver behaves, by its connection's name, or for one of its queues by `connection:queue`.
#[derive(Clone, Copy, Debug)]
enum Does {
    Answer(u64),
    AnswerAfter(Duration, u64),
    Stall,
    Fail,
    Panic,
    NotCount,
}

/// The drivers, and what happened to them.
#[derive(Clone, Default)]
struct Backend {
    does: Arc<Mutex<BTreeMap<String, Does>>>,
    asked: Arc<AtomicUsize>,
    /// How often each queue was asked for, by `connection:queue`.
    each: Arc<Mutex<BTreeMap<String, usize>>>,
    cancelled: Arc<AtomicUsize>,
}

impl Backend {
    fn new(does: &[(&str, Does)]) -> Self {
        let backend = Self::default();
        for (name, does) in does {
            backend.set(name, *does);
        }
        backend
    }

    fn set(&self, name: &str, does: Does) {
        self.does.lock().unwrap().insert(name.to_owned(), does);
    }

    fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }

    fn asked_for(&self, queue: &str) -> usize {
        self.each.lock().unwrap().get(queue).copied().unwrap_or(0)
    }
}

impl ServiceProvider for Backend {
    fn register(&self, app: &mut Registrar) {
        let backend = self.clone();
        app.queue().extend("probe", move |_, definition| {
            let (backend, name) = (backend.clone(), definition.name().to_owned());
            async move { Ok(ProbeDriver { name, backend }) }
        });
    }
}

struct ProbeDriver {
    name: String,
    backend: Backend,
}

/// Counts a question that was dropped before it was answered.
struct Cancelled(Arc<AtomicUsize>, bool);

impl Drop for Cancelled {
    fn drop(&mut self) {
        if !self.1 {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
}

impl Driver for ProbeDriver {
    type Job = NoJob;

    async fn push(&self, _: &str, _: String, _: Duration) -> laravel::Result<()> {
        Ok(())
    }

    async fn reserve(&self, _: &[String]) -> laravel::Result<Option<NoJob>> {
        Ok(None)
    }

    async fn clear(&self, _: &str) -> laravel::Result<u64> {
        Ok(0)
    }

    async fn sizes(&self, queue: &str) -> laravel::Result<Option<QueueSizes>> {
        self.backend.asked.fetch_add(1, Ordering::SeqCst);
        let name = format!("{}:{queue}", self.name);
        *self.backend.each.lock().unwrap().entry(name).or_default() += 1;
        let mut cancelled = Cancelled(Arc::clone(&self.backend.cancelled), false);
        let does = {
            let does = self.backend.does.lock().unwrap();
            let own = does.get(&format!("{}:{queue}", self.name));
            *own.unwrap_or(&does[&self.name])
        };
        let count = |pending| {
            Ok(Some(QueueSizes {
                pending,
                ..QueueSizes::default()
            }))
        };
        let answer = match does {
            Does::Answer(pending) => count(pending),
            Does::AnswerAfter(delay, pending) => {
                tokio::time::sleep(delay).await;
                count(pending)
            }
            Does::Stall => std::future::pending().await,
            Does::Fail => Err(laravel::Error::msg(CANARY)),
            Does::Panic => panic!("the driver panicked"),
            Does::NotCount => Ok(None),
        };
        cancelled.1 = true;

        answer
    }
}

struct NoJob;

impl ReservedJob for NoJob {
    fn queue(&self) -> &str {
        "default"
    }

    fn payload(&self) -> &str {
        "{}"
    }

    fn attempts(&self) -> u32 {
        1
    }

    async fn renew(&self) -> laravel::Result<Reservation> {
        Ok(Reservation::Held)
    }

    async fn delete(&self) -> laravel::Result<Reservation> {
        Ok(Reservation::Held)
    }

    async fn release(&self, _: Duration) -> laravel::Result<Reservation> {
        Ok(Reservation::Held)
    }
}

struct Anyone;

impl spinto::Authorize for Anyone {
    async fn authorize(&self, _: &Request) -> laravel::Result<bool> {
        Ok(true)
    }
}

/// A host whose queue connections are the backend's, plus `sync`.
fn host(backend: &Backend) -> Application {
    let names: Vec<String> = backend.does.lock().unwrap().keys().cloned().collect();
    let provider = backend.clone();

    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("WORKFLOW_STORE", "memory"),
            ("SPINTO_MCP_TOKEN", TOKEN),
        ])
        .with_config(move |config, _| {
            config.queue.connections.clear();
            config.queue.default = "sync".into();
            config.queue.add_connection("sync", ConnectionConfig::Sync);
            for name in names.iter().filter(|name| !name.contains(':')) {
                config
                    .queue
                    .add_connection(name, ConnectionConfig::custom("probe"));
            }
        })
        .with_providers(move |providers| {
            providers.add(provider);
            providers.add(spinto::Spinto::new().authorize(Anyone));
        })
        .create()
}

fn depth<'a>(depths: &'a [QueueDepth], connection: &str) -> &'a QueueDepth {
    depths
        .iter()
        .find(|depth| depth.connection == connection)
        .unwrap_or_else(|| panic!("{connection} is listed"))
}

/// New queue names on a connection, as `depths_and` takes them.
fn named(connection: &str, from: usize, count: usize) -> Vec<(String, String)> {
    (from..from + count)
        .map(|n| (connection.to_owned(), format!("queue{n}")))
        .collect()
}

async fn list_queues(app: &Application, queues: &[String]) -> Value {
    call(app, "list_queues", json!({ "queues": queues })).await
}

async fn call(app: &Application, tool: &str, arguments: Value) -> Value {
    let call = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": tool, "arguments": arguments },
    });
    let answer = app
        .post("/spinto/mcp")
        .header("host", "localhost")
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .body(call.to_string())
        .await;
    answer.assert_ok();

    answer.json()["result"].clone()
}

fn state(depth: &QueueDepth) -> (ProbeState, Option<ProbeReason>) {
    let probe = depth.probe.as_ref().expect("a probe");
    (probe.state, probe.reason)
}

/// Nothing about the queue reads as a count, and its reason isn't the driver's own error.
fn assert_no_counts(depth: &QueueDepth) {
    for count in [&depth.pending, &depth.delayed, &depth.reserved] {
        assert!(
            matches!(count, Known::Unknown { .. } | Known::Unsupported { .. }),
            "{}: {count:?}",
            depth.connection
        );
    }
}

/// The most a read may take: the deadline every driver shares, and room for a busy machine.
fn budget() -> Duration {
    Duration::from_secs(SIZES_TIMEOUT_SECONDS.unsigned_abs()) + Duration::from_millis(900)
}

#[laravel::test]
async fn the_wait_doesnt_grow_with_the_number_of_dead_connections() {
    for dead in [1, 5, 10] {
        let names: Vec<String> = (0..dead).map(|n| format!("dead{n}")).collect();
        let mut does: Vec<(&str, Does)> = names
            .iter()
            .map(|name| (name.as_str(), Does::Stall))
            .collect();
        does.push(("alive", Does::Answer(7)));
        let backend = Backend::new(&does);

        let started = Instant::now();
        let depths = host(&backend)
            .scope(async || Queues::new().depths().await)
            .await;
        let took = started.elapsed();

        assert!(took < budget(), "{dead} dead connections took {took:?}");
        assert_eq!(state(depth(&depths, "alive")), (ProbeState::Fresh, None));
        assert_eq!(depth(&depths, "alive").pending, Known::value(7));
        for name in &names {
            let dead = depth(&depths, name);
            assert_eq!(
                state(dead),
                (ProbeState::Unavailable, Some(ProbeReason::TimedOut))
            );
            assert_no_counts(dead);
        }
        // The deadline cancels what's still being asked.
        assert_eq!(backend.cancelled.load(Ordering::SeqCst), dead);
    }
}

#[laravel::test]
async fn the_environment_asks_no_driver() {
    let backend = Backend::new(&[("dead", Does::Stall), ("alive", Does::Answer(3))]);
    let app = host(&backend);

    let started = Instant::now();
    let before = app.scope(async || Queues::new().capabilities().await).await;
    app.get("/spinto/environment").await.assert_ok();

    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(backend.asked(), 0);
    for size in before.sizes.iter().filter(|size| size.driver == "probe") {
        assert_eq!(
            size.probe.as_ref().expect("a probe").state,
            ProbeState::NotAsked
        );
        assert!(matches!(size.accuracy, Known::Unknown { .. }));
    }

    // Once the queues have been read, the environment says what came of it, still without asking.
    app.scope(async || Queues::new().depths().await).await;
    let asked = backend.asked();
    let after = app.scope(async || Queues::new().capabilities().await).await;
    let size = |name: &str| {
        after
            .sizes
            .iter()
            .find(|size| size.connection == name)
            .expect("listed")
    };
    assert_eq!(backend.asked(), asked);
    assert_eq!(size("alive").accuracy, Known::value(SizeAccuracy::Exact));
    assert!(matches!(size("dead").accuracy, Known::Unknown { .. }));
    assert!(matches!(size("sync").accuracy, Known::Unsupported { .. }));
}

/// The framework has no error type for a driver it was built without, so Spinto recognises the
/// error by its text. This asks the framework itself: when its wording changes, this fails, rather
/// than such a connection reading as a driver that's down.
#[laravel::test]
async fn a_driver_the_framework_was_built_without_is_recognised_by_its_error() {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("QUEUE_CONNECTION", "sync")])
        .with_config(|config, _| {
            config.queue.connections.clear();
            config.queue.default = "redis".into();
            config
                .queue
                .add_connection("redis", ConnectionConfig::Redis(Default::default()));
            config
                .queue
                .add_connection("sqs", ConnectionConfig::Sqs(Default::default()));
        })
        .create();

    let depths = app.scope(async || Queues::new().depths().await).await;

    for connection in ["redis", "sqs"] {
        let depth = depth(&depths, connection);
        assert_eq!(
            state(depth),
            (ProbeState::Unsupported, Some(ProbeReason::NotCompiled)),
            "{connection}"
        );
        assert_no_counts(depth);
    }
}

#[laravel::test]
async fn a_driver_that_stops_answering_keeps_its_last_counts_marked_stale() {
    let backend = Backend::new(&[("jobs", Does::Answer(4))]);
    let app = host(&backend);

    let first = app.scope(async || Queues::new().depths().await).await;
    assert_eq!(state(depth(&first, "jobs")), (ProbeState::Fresh, None));

    backend.set("jobs", Does::Fail);
    tokio::time::sleep(probes::FRESH_FOR + Duration::from_millis(50)).await;
    let second = app.scope(async || Queues::new().depths().await).await;
    let stale = depth(&second, "jobs");
    let probe = stale.probe.as_ref().expect("a probe");

    assert_eq!(state(stale), (ProbeState::Stale, Some(ProbeReason::Failed)));
    assert_eq!(stale.pending, Known::value(4));
    assert_eq!(probe.last_success_at, Some(stale.provenance.read_at));
    assert!(probe.asked_at > probe.last_success_at);
    assert!(!serde_json::to_string(&second).unwrap().contains("canary"));

    // Left alone while it's failing: the next read answers at once, from what Spinto has.
    let asked = backend.asked();
    let started = Instant::now();
    let third = app.scope(async || Queues::new().depths().await).await;
    assert_eq!(backend.asked(), asked);
    assert!(started.elapsed() < Duration::from_millis(500));
    assert_eq!(depth(&third, "jobs"), stale);
}

#[laravel::test]
async fn a_driver_that_stays_down_holds_up_one_read() {
    let backend = Backend::new(&[("dead", Does::Stall)]);
    let app = host(&backend);
    app.scope(async || Queues::new().depths().await).await;
    tokio::time::sleep(probes::FIRST_PAUSE).await;

    // Its pause is over, so it's asked again, but nobody waits out its silence again.
    let started = Instant::now();
    let again = app.scope(async || Queues::new().depths().await).await;

    assert_eq!(backend.asked(), 2);
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(
        state(depth(&again, "dead")),
        (ProbeState::Unavailable, Some(ProbeReason::TimedOut))
    );
}

#[laravel::test]
async fn a_connection_thats_being_left_alone_is_asked_for_no_new_queue() {
    for failing in [Does::Fail, Does::Stall] {
        let backend = Backend::new(&[("jobs", Does::Answer(4))]);
        let app = host(&backend);
        app.scope(async || {
            let queues = Queues::new();
            queues.depths().await;
            backend.set("jobs", failing);
            tokio::time::sleep(probes::FRESH_FOR + Duration::from_millis(50)).await;
            queues.depths().await;

            let asked = backend.asked();
            let started = Instant::now();
            for call in 0..14 {
                let depths = queues
                    .depths_and(&named("jobs", call * 20, 20))
                    .await
                    .unwrap();
                let own = depth(&depths, "jobs");
                assert_eq!(state(own).0, ProbeState::Stale);
                assert_eq!(own.pending, Known::value(4));
                for new in depths
                    .iter()
                    .filter(|depth| depth.queue.starts_with("queue"))
                {
                    assert_eq!(
                        state(new),
                        (ProbeState::NotAsked, Some(ProbeReason::Paused))
                    );
                    assert_no_counts(new);
                }
            }
            assert_eq!(backend.asked(), asked, "{failing:?}");
            assert!(started.elapsed() < Duration::from_secs(1));
        })
        .await;
    }
}

/// Questions that are asked together and fail together are one failure of the connection, so its
/// pause is the first one and not the longest.
#[laravel::test]
async fn many_queues_that_fail_together_pause_their_connection_once() {
    let backend = Backend::new(&[("jobs", Does::Fail)]);
    let app = host(&backend);
    app.scope(async || {
        let queues = Queues::new();
        queues.depths_and(&named("jobs", 0, 20)).await.unwrap();
        tokio::time::sleep(probes::FIRST_PAUSE + Duration::from_millis(50)).await;
        backend.set("jobs", Does::Answer(1));

        let new = queues.depth("jobs", "new").await.unwrap();
        assert_eq!(state(&new), (ProbeState::Fresh, None));
    })
    .await;
}

/// An error about one queue, as for a name that doesn't exist, says nothing about the others.
#[laravel::test]
async fn one_queue_that_fails_doesnt_stop_the_others_on_its_connection() {
    let backend = Backend::new(&[("jobs", Does::Answer(4)), ("jobs:missing", Does::Fail)]);
    let app = host(&backend);
    app.scope(async || {
        let queues = Queues::new();
        for round in 0..3 {
            let missing = queues.depth("jobs", "missing").await.unwrap();
            assert_eq!(
                state(&missing),
                (ProbeState::Unavailable, Some(ProbeReason::Failed))
            );
            let depths = queues.depths_and(&named("jobs", round, 1)).await.unwrap();
            assert_eq!(state(depth(&depths, "jobs")), (ProbeState::Fresh, None));

            let depths = queues
                .depths_and(&named("jobs", 10 + round, 1))
                .await
                .unwrap();
            assert_eq!(state(depths.last().unwrap()), (ProbeState::Fresh, None));
            tokio::time::sleep(probes::FRESH_FOR + Duration::from_millis(50)).await;
        }

        backend.set("jobs:typo", Does::Fail);
        queues.depths().await;
        queues.depth("jobs", "typo").await.unwrap();
        let new = queues.depth("jobs", "new").await.unwrap();
        assert_eq!(state(&new), (ProbeState::Fresh, None));
    })
    .await;
}

/// The connection's own queue says whether a failure is the driver's, so it's asked beside a named one.
#[laravel::test]
async fn a_name_that_doesnt_exist_hides_no_queue_beside_it_or_after_it() {
    let slow = Does::AnswerAfter(Duration::from_millis(100), 4);
    let backend = Backend::new(&[("jobs", slow), ("jobs:missing", Does::Fail)]);
    host(&backend)
        .scope(async || {
            let mut names = vec![("jobs".to_owned(), "missing".to_owned())];
            names.extend(named("jobs", 0, 19));
            let depths = Queues::new().depths_and(&names).await.unwrap();
            for row in depths.iter().filter(|row| row.connection == "jobs") {
                let expected = if row.queue == "missing" {
                    (ProbeState::Unavailable, Some(ProbeReason::Failed))
                } else {
                    (ProbeState::Fresh, None)
                };
                assert_eq!(state(row), expected, "{}", row.queue);
            }
        })
        .await;

    let backend = Backend::new(&[("jobs", Does::Answer(4)), ("jobs:missing", Does::Fail)]);
    host(&backend)
        .scope(async || {
            let queues = Queues::new();
            queues.depth("jobs", "missing").await.unwrap();
            let next = queues.depth("jobs", "emails").await.unwrap();
            assert_eq!(state(&next), (ProbeState::Fresh, None));
        })
        .await;
}

/// When a pause ends, one question finds out whether the driver is back, however many readers there
/// are and whatever they name. When it is, the same read asks for the rest.
#[laravel::test]
async fn one_question_ends_a_pause() {
    for failing in [Does::Fail, Does::Stall] {
        let backend = Backend::new(&[("jobs", Does::Answer(4))]);
        let app = host(&backend);
        app.scope(async || {
            let queues = Queues::new();
            queues.depths().await;
            backend.set("jobs", failing);
            tokio::time::sleep(probes::FRESH_FOR + Duration::from_millis(50)).await;
            queues.depths().await;
            tokio::time::sleep(probes::FIRST_PAUSE + Duration::from_millis(50)).await;

            let asked = backend.asked();
            let started = Instant::now();
            let names: Vec<_> = (0..6).map(|n| named("jobs", n * 20, 20)).collect();
            let (a, b, c, d, e, f) = tokio::join!(
                queues.depths_and(&names[0]),
                queues.depths_and(&names[1]),
                queues.depths_and(&names[2]),
                queues.depths_and(&names[3]),
                queues.depths_and(&names[4]),
                queues.depths_and(&names[5]),
            );
            assert_eq!(backend.asked(), asked + 1, "{failing:?}");
            assert!(started.elapsed() < Duration::from_secs(1));
            for depths in [a, b, c, d, e, f] {
                let depths = depths.unwrap();
                assert_eq!(state(depth(&depths, "jobs")).0, ProbeState::Stale);
                assert_eq!(
                    state(depths.last().unwrap()),
                    (ProbeState::NotAsked, Some(ProbeReason::Paused))
                );
            }

            backend.set("jobs", Does::Answer(5));
            // A driver that never answers settles when the question is cancelled.
            let settles = Duration::from_secs(SIZES_TIMEOUT_SECONDS.unsigned_abs());
            tokio::time::sleep(settles + 2 * probes::FIRST_PAUSE + Duration::from_millis(100))
                .await;
            let depths = queues.depths_and(&names[0]).await.unwrap();
            for row in depths.iter().filter(|row| row.connection == "jobs") {
                assert_eq!(state(row), (ProbeState::Fresh, None), "{}", row.queue);
            }
        })
        .await;
    }
}

/// During its connection's pause, a queue that answered last time has one question of its own, and
/// none when that failed.
#[laravel::test]
async fn a_queue_that_answered_is_asked_once_during_its_connections_pause() {
    let backend = Backend::new(&[("jobs", Does::Answer(4))]);
    let app = host(&backend);
    app.scope(async || {
        let queues = Queues::new();
        let emails = [("jobs".to_owned(), "emails".to_owned())];
        queues.depths_and(&emails).await.unwrap();
        backend.set("jobs", Does::Fail);
        tokio::time::sleep(probes::FRESH_FOR + Duration::from_millis(50)).await;
        queues.depths().await;
        tokio::time::sleep(probes::FIRST_PAUSE + Duration::from_millis(50)).await;
        // The second pause of the connection: 10 seconds. The queue's own first one is 5.
        queues.depths().await;

        queues.depths_and(&emails).await.unwrap();
        assert_eq!(backend.asked_for("jobs:emails"), 2);
        tokio::time::sleep(probes::FIRST_PAUSE + Duration::from_millis(50)).await;
        queues.depths_and(&emails).await.unwrap();
        assert_eq!(backend.asked_for("jobs:emails"), 2);
    })
    .await;
}

/// 256 named queues hold the last counts of a driver that's down. They take no other connection's
/// room, and once the driver answers they make way for a new name.
#[laravel::test]
async fn queues_that_failed_once_make_way_when_their_driver_is_back() {
    let backend = Backend::new(&[("jobs", Does::Answer(4)), ("other", Does::Answer(2))]);
    let app = host(&backend);
    app.scope(async || {
        let queues = Queues::new();
        let names = named("jobs", 0, probes::MAX_REMEMBERED);
        queues.depths_and(&names).await.unwrap();
        backend.set("jobs", Does::Fail);
        tokio::time::sleep(probes::FRESH_FOR + Duration::from_millis(50)).await;
        let depths = queues.depths_and(&names).await.unwrap();
        assert!(
            depths
                .iter()
                .all(|row| row.connection != "jobs" || row.pending == Known::value(4))
        );

        let other = queues.depth("other", "emails").await.unwrap();
        assert_eq!(state(&other), (ProbeState::Fresh, None));

        backend.set("jobs", Does::Answer(5));
        tokio::time::sleep(probes::FIRST_PAUSE + Duration::from_millis(50)).await;
        let new = queues.depth("jobs", "new").await.unwrap();
        assert_eq!(state(&new), (ProbeState::Fresh, None));
        assert_eq!(new.pending, Known::value(5));
    })
    .await;
}

#[laravel::test]
async fn naming_queues_costs_no_other_queue_its_last_counts() {
    let backend = Backend::new(&[
        ("busy", Does::Answer(1)),
        ("idle", Does::Answer(9)),
        ("jobs", Does::Answer(4)),
    ]);
    let app = host(&backend);
    app.scope(async || {
        let queues = Queues::new();
        let emails = [("jobs".to_owned(), "emails".to_owned())];
        queues.depths_and(&emails).await.unwrap();
        backend.set("jobs", Does::Fail);
        tokio::time::sleep(probes::FRESH_FOR + Duration::from_millis(50)).await;
        queues.depths_and(&emails).await.unwrap();

        let many = probes::MAX_REMEMBERED + 20;
        for (connection, queue) in named("busy", 0, many) {
            queues.depth(&connection, &queue).await.unwrap();
        }
        // Spinto remembers only so many: the first of them is asked again, and the last isn't.
        let last = format!("queue{}", many - 1);
        queues.depth("busy", &last).await.unwrap();
        assert_eq!(backend.asked_for(&format!("busy:{last}")), 1);
        queues.depth("busy", "queue0").await.unwrap();
        assert_eq!(backend.asked_for("busy:queue0"), 2);

        // `idle` was asked before all of them, and goes down only now.
        backend.set("idle", Does::Fail);
        tokio::time::sleep(probes::FRESH_FOR + Duration::from_millis(50)).await;
        let depths = queues.depths_and(&emails).await.unwrap();
        assert_eq!(depth(&depths, "idle").pending, Known::value(9));
        for row in depths {
            if row.connection == "jobs" {
                assert_eq!(
                    state(&row),
                    (ProbeState::Stale, Some(ProbeReason::Failed)),
                    "{}",
                    row.queue
                );
                assert_eq!(row.pending, Known::value(4));
            }
        }
    })
    .await;
}

#[laravel::test]
async fn an_answer_is_reused_for_a_second_and_then_asked_for_again() {
    assert_eq!(probes::FRESH_FOR, Duration::from_secs(1));
    let backend = Backend::new(&[("jobs", Does::Answer(4))]);
    let app = host(&backend);
    app.scope(async || {
        let queues = Queues::new();
        for _ in 0..5 {
            queues.depths().await;
        }
        assert_eq!(backend.asked(), 1);

        backend.set("jobs", Does::Answer(5));
        tokio::time::sleep(Duration::from_millis(1_050)).await;
        let depths = queues.depths().await;
        assert_eq!(backend.asked(), 2);
        assert_eq!(depth(&depths, "jobs").pending, Known::value(5));
    })
    .await;
}

/// The answer's time belongs to the last question, so a read that doesn't wait for one has none.
#[laravel::test]
async fn a_question_without_an_answer_yet_has_no_time_of_an_earlier_one() {
    let backend = Backend::new(&[("jobs", Does::Fail)]);
    let app = host(&backend);
    app.scope(async || {
        let queues = Queues::new();
        let first = queues.depths().await;
        let first = depth(&first, "jobs").probe.clone().expect("a probe");
        assert!(first.answered_at.is_some());

        backend.set("jobs", Does::Stall);
        tokio::time::sleep(probes::FIRST_PAUSE + Duration::from_millis(50)).await;
        let second = queues.depths().await;
        let second = depth(&second, "jobs").probe.clone().expect("a probe");
        assert!(second.asked_at > first.asked_at);
        assert_eq!(second.answered_at, None);
        assert_eq!(second.reason, Some(ProbeReason::Failed));
    })
    .await;
}

/// The first read after several drivers stop may have no time left for one that works. It doesn't
/// call that one unavailable, and the next read has its counts.
#[laravel::test]
async fn a_driver_the_deadline_left_no_time_for_isnt_called_unavailable() {
    let names: Vec<String> = (0..probes::MAX_ASKED_AT_ONCE)
        .map(|n| format!("dead{n:02}"))
        .collect();
    let mut does: Vec<(&str, Does)> = names
        .iter()
        .map(|name| (name.as_str(), Does::Stall))
        .collect();
    let slow = Does::AnswerAfter(Duration::from_millis(150), 7);
    does.push(("healthy", slow));
    let backend = Backend::new(&does);
    let app = host(&backend);
    app.scope(async || {
        let queues = Queues::new();
        let first = queues.depths().await;
        assert_eq!(
            state(depth(&first, "healthy")),
            (ProbeState::NotAsked, Some(ProbeReason::OutOfTime))
        );
        assert_no_counts(depth(&first, "healthy"));

        // It was asked as the first read ended, so the next one only joins the question.
        let started = Instant::now();
        let second = queues.depths().await;
        assert_eq!(state(depth(&second, "healthy")), (ProbeState::Fresh, None));
        assert!(started.elapsed() < Duration::from_secs(1));
    })
    .await;
}

/// What an agent reads as text says that the counts are old, as the record does.
#[laravel::test]
async fn an_agents_text_marks_counts_from_an_earlier_answer() {
    let backend = Backend::new(&[("jobs", Does::Answer(4))]);
    let app = host(&backend);
    let text = |answer: &Value| answer["content"][0]["text"].as_str().unwrap().to_owned();
    let fresh = text(&list_queues(&app, &[]).await);
    assert!(
        fresh.contains("4 pending") && !fresh.contains("STALE"),
        "{fresh}"
    );

    backend.set("jobs", Does::Fail);
    tokio::time::sleep(probes::FRESH_FOR + Duration::from_millis(50)).await;
    let stale = text(&list_queues(&app, &[]).await);
    let line = stale
        .lines()
        .find(|line| line.starts_with("jobs:"))
        .unwrap();
    assert!(line.contains("4 pending"), "{line}");
    assert!(line.contains("STALE: these counts are from"), "{line}");
}

#[laravel::test]
async fn an_agents_text_says_that_a_driver_is_being_asked() {
    let backend = Backend::new(&[("jobs", Does::Stall)]);
    let app = host(&backend);
    let sizes = async || {
        let answer = call(&app, "get_runtime_capabilities", json!({})).await;
        let text = answer["content"][0]["text"].as_str().unwrap().to_owned();
        text.lines()
            .find(|line| line.starts_with("Queue sizes:"))
            .unwrap()
            .to_owned()
    };
    assert!(sizes().await.contains("not asked yet"));

    let asking = app.scope(async || Queues::new().depths().await);
    let during = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        sizes().await
    };
    let (_, during) = tokio::join!(asking, during);
    assert!(during.contains("being asked now"), "{during}");
    assert!(!during.contains("not asked yet"), "{during}");
}

#[laravel::test]
async fn an_agent_names_at_most_twenty_queues_of_at_most_128_characters() {
    let backend = Backend::new(&[("jobs", Does::Answer(4))]);
    let app = host(&backend);
    let names =
        |count: usize| -> Vec<String> { (0..count).map(|n| format!("jobs:q{n}")).collect() };
    let long = |length: usize| vec![format!("jobs:{}", "q".repeat(length - 5))];

    for allowed in [names(20), long(128)] {
        assert_ne!(list_queues(&app, &allowed).await["isError"], true);
    }
    let asked = backend.asked();
    for refused in [names(21), long(129)] {
        assert_eq!(list_queues(&app, &refused).await["isError"], true);
    }
    assert_eq!(backend.asked(), asked, "a refused call asks nothing");
}

#[laravel::test]
async fn readers_at_the_same_time_share_one_question() {
    let backend = Backend::new(&[("slow", Does::AnswerAfter(Duration::from_millis(300), 9))]);
    let app = host(&backend);

    let (one, two, three) = app
        .scope(async || {
            let queues = Queues::new();
            tokio::join!(queues.depths(), queues.depths(), queues.depths())
        })
        .await;

    assert_eq!(backend.asked(), 1);
    for depths in [&one, &two, &three] {
        assert_eq!(depth(depths, "slow").pending, Known::value(9));
    }
}

#[laravel::test]
async fn a_driver_that_panics_or_doesnt_count_settles_like_any_other() {
    let backend = Backend::new(&[("broken", Does::Panic), ("silent", Does::NotCount)]);
    let app = host(&backend);

    let started = Instant::now();
    let depths = app.scope(async || Queues::new().depths().await).await;

    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(
        state(depth(&depths, "broken")),
        (ProbeState::Unavailable, Some(ProbeReason::Failed))
    );
    assert_eq!(
        state(depth(&depths, "silent")),
        (ProbeState::Unsupported, Some(ProbeReason::DoesNotCount))
    );
    assert_eq!(
        state(depth(&depths, "sync")),
        (ProbeState::Unsupported, Some(ProbeReason::KeepsNoJobs))
    );
    depths.iter().for_each(assert_no_counts);
}

#[laravel::test]
async fn more_dead_connections_than_one_read_asks_still_ends_on_time() {
    let names: Vec<String> = (0..probes::MAX_ASKED_AT_ONCE + 4)
        .map(|n| format!("dead{n:02}"))
        .collect();
    let does: Vec<(&str, Does)> = names
        .iter()
        .map(|name| (name.as_str(), Does::Stall))
        .collect();
    let backend = Backend::new(&does);

    let started = Instant::now();
    let depths = host(&backend)
        .scope(async || Queues::new().depths().await)
        .await;

    assert!(started.elapsed() < budget());
    let unasked = depths
        .iter()
        .filter(|depth| state(depth) == (ProbeState::NotAsked, Some(ProbeReason::OutOfTime)))
        .count();
    assert!(unasked <= 4, "{unasked} weren't asked");
    depths.iter().for_each(assert_no_counts);
}

#[test]
fn the_pause_after_a_failure_doubles_up_to_a_minute() {
    let pauses: Vec<u64> = (1..=6).map(|n| probes::pause(n).as_secs()).collect();

    assert_eq!(pauses, [5, 10, 20, 40, 60, 60]);
    assert_eq!(probes::pause(u32::MAX), probes::LONGEST_PAUSE);
}

/// The page, its partial reload, the report and the MCP tool read the same records, and none of
/// them carries the driver's own error.
#[laravel::test]
async fn every_surface_says_the_same_about_a_failing_driver() {
    let backend = Backend::new(&[("down", Does::Fail), ("up", Does::Answer(2))]);
    let app = host(&backend);

    let page = app.get("/spinto/queues").await;
    page.assert_ok();
    let html = page.text();
    let script = html
        .split_once(r#"<script data-page="app" type="application/json">"#)
        .and_then(|(_, rest)| rest.split_once("</script>"))
        .map_or("", |(json, _)| json);
    let visit: Value = serde_json::from_str(script).expect("page props");
    let reload = app
        .get("/spinto/queues")
        .header("x-inertia", "true")
        .header("x-inertia-version", visit["version"].as_str().unwrap_or(""))
        .header("x-inertia-partial-component", "Queues/Index")
        .header("x-inertia-partial-data", "rows")
        .await;
    reload.assert_ok();
    let report = app
        .get("/spinto/reports/queues?format=json&sections=queues")
        .await;
    report.assert_ok();

    // Each surface's queue rows, and everything it answered.
    let mut seen = vec![
        ("page", visit["props"]["rows"].clone(), html.to_string()),
        (
            "reload",
            reload.json()["props"]["rows"].clone(),
            reload.text().to_string(),
        ),
        (
            "report",
            report.json()["records"]["queues"].clone(),
            report.text().to_string(),
        ),
    ];
    if cfg!(feature = "mcp") {
        let call = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "list_queues", "arguments": {} },
        });
        let mcp = app
            .post("/spinto/mcp")
            .header("host", "localhost")
            .header("authorization", format!("Bearer {TOKEN}"))
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2025-06-18")
            .body(call.to_string())
            .await;
        mcp.assert_ok();
        seen.push((
            "mcp",
            mcp.json()["result"]["structuredContent"]["result"].clone(),
            mcp.text().to_string(),
        ));
    }

    for (surface, rows, text) in &seen {
        let rows = rows
            .as_array()
            .unwrap_or_else(|| panic!("{surface}: {rows}"));
        let row = |name: &str| {
            rows.iter()
                .find(|row| row["connection"] == name)
                .unwrap_or_else(|| panic!("{surface} lists {name}"))
        };
        assert_eq!(row("down")["probe"]["state"], "unavailable", "{surface}");
        assert_eq!(row("down")["probe"]["reason"], "failed", "{surface}");
        assert_eq!(row("down")["pending"]["state"], "unknown", "{surface}");
        assert_eq!(row("up")["probe"]["state"], "fresh", "{surface}");
        assert_eq!(row("up")["pending"]["value"], 2, "{surface}");
        for part in ["canary", "arn:aws", "10.0.0.7"] {
            assert!(!text.contains(part), "{surface} shows the driver's error");
        }
    }
}
