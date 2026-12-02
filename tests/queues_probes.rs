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

/// How a connection's driver behaves, by the connection's name.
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

    async fn sizes(&self, _: &str) -> laravel::Result<Option<QueueSizes>> {
        self.backend.asked.fetch_add(1, Ordering::SeqCst);
        let mut cancelled = Cancelled(Arc::clone(&self.backend.cancelled), false);
        let does = self.backend.does.lock().unwrap()[&self.name];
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
            for name in &names {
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

    let seen = [
        visit["props"]["rows"].clone(),
        reload.json()["props"]["rows"].clone(),
        report.json()["records"]["queues"].clone(),
        mcp.json()["result"]["structuredContent"]["result"].clone(),
    ];
    for (surface, rows) in ["page", "reload", "report", "mcp"].iter().zip(&seen) {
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
    }
    for (surface, text) in [
        ("page", html.to_string()),
        ("reload", reload.text().to_string()),
        ("report", report.text().to_string()),
        ("mcp", mcp.text().to_string()),
    ] {
        for part in ["canary", "arn:aws", "10.0.0.7"] {
            assert!(!text.contains(part), "{surface} shows the driver's error");
        }
    }
}
