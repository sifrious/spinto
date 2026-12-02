//! Spinto's observer against real worker processes. The example application's `queue:work` runs the
//! onboarding workflow on PostgreSQL; the test kills that worker with SIGKILL while it builds the
//! welcome pack, starts another, and checks what Spinto shows once the run completes: the try the
//! killed worker cut short beside the tries the runtime counted, both attempts of the job, the
//! links between the run and its jobs, the attempt tree, and the killed worker no longer seen.
//! It reads everything twice, through the reader in this process and through `spinto:mcp`.
//!
//! It needs PostgreSQL and the example binary, takes about two minutes because the killed job's
//! reservation has to lapse, and drops every table in the database it's given:
//!
//! ```shell
//! cargo build
//! SPINTO_OBSERVATIONS_DATABASE_URL=postgres://127.0.0.1/spinto_observations \
//!     cargo test --test observations_postgres -- --ignored --nocapture
//! ```
//!
//! With `SPINTO_WRITE_FIXTURES=1` it rewrites `tests/fixtures/observations.*.json`, and with
//! `SPINTO_EVIDENCE_DIR` it keeps the workers' logs and every answer there.

#![cfg(feature = "mcp")]

mod mcp_support;

use std::path::{Path, PathBuf};
use std::process::{Child, Stdio as Piped};
use std::time::{Duration, Instant};

use laravel::Application;
use laravel::db::{self, col};
use mcp_support::{Stdio, example, structured, text};
use serde_json::{Value, json};
use spinto::contracts::observations::WorkerLiveness;
use spinto::contracts::{
    Activity, AttemptOutcome, CheckOutcome, Known, RunDetail, RunStatus, Source, TimelineKind,
};
use spinto::observations::JobFilters;
use spinto::workflows::Reader;

const PACK: &str = "step:build welcome pack";
const SECRETS: [&str; 2] = ["tok_live_demo_", "sk_test_demo_"];

fn database_url() -> String {
    std::env::var("SPINTO_OBSERVATIONS_DATABASE_URL")
        .expect("set SPINTO_OBSERVATIONS_DATABASE_URL to a PostgreSQL database this test may wipe")
}

fn envs() -> Vec<(&'static str, String)> {
    vec![
        ("DB_CONNECTION", "postgres".to_owned()),
        ("DATABASE_URL", database_url()),
        ("WORKFLOW_STORE", "database".to_owned()),
        ("QUEUE_CONNECTION", "database".to_owned()),
    ]
}

fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(spinto::Spinto::new());
        })
        .with_envs(envs())
        .create()
}

fn evidence() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("SPINTO_EVIDENCE_DIR")?);
    std::fs::create_dir_all(&dir).expect("the evidence directory exists");
    Some(dir)
}

fn keep(name: &str, contents: &str) {
    if let Some(dir) = evidence() {
        std::fs::write(dir.join(name), contents).expect("the evidence is written");
    }
}

fn keep_json(name: &str, value: &impl serde::Serialize) {
    keep(
        name,
        &serde_json::to_string_pretty(value).expect("serializes"),
    );
}

fn command(args: &[&str]) -> std::process::Command {
    let envs = envs();
    let pairs: Vec<(&str, &str)> = envs
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let mut command = example(&pairs);
    command.args(args).env("LOG_LEVEL", "info");
    command
}

/// Run an example command and return what it printed.
fn run(args: &[&str]) -> String {
    let output = command(args).output().expect("the example binary runs");
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.status.success(),
        "`onboarding {}` failed: {printed}",
        args.join(" ")
    );
    printed
}

/// A queue worker that logs to the evidence directory and stops when the test ends.
struct Worker(Child);

impl Worker {
    fn start(name: &str) -> Self {
        let log = evidence().map_or_else(Piped::null, |dir| {
            Piped::from(std::fs::File::create(dir.join(format!("{name}.log"))).expect("a log file"))
        });
        let child = command(&["queue:work", "--sleep", "1"])
            .stdout(Piped::null())
            .stderr(log)
            .spawn()
            .expect("queue:work starts");
        println!("{name} started, pid {}", child.id());

        Self(child)
    }

    fn pid(&self) -> u32 {
        self.0.id()
    }

    /// SIGKILL: the worker gets no chance to finish or release its job.
    fn kill(mut self) {
        self.0.kill().expect("the worker is killed");
        self.0.wait().expect("the worker exits");
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn detail(run: &str) -> RunDetail {
    Reader::new()
        .run(run)
        .await
        .expect("the reader reads the run")
        .expect("the run exists")
}

async fn eventually<F: AsyncFnMut() -> bool>(seconds: u64, what: &str, mut done: F) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while !done().await {
        assert!(
            Instant::now() < deadline,
            "timed out after {seconds}s waiting until {what}"
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    println!("{what}");
}

async fn count(table: &str, run: &str, column: &str, value: &str) -> u64 {
    db::table(table)
        .filter(
            col(if table == "side_effects" {
                "run_id"
            } else {
                "subject"
            })
            .eq(run),
        )
        .filter(col(column).eq(value))
        .count()
        .await
        .expect("the table is readable")
}

fn write_fixture(name: &str, value: &impl serde::Serialize) {
    if std::env::var("SPINTO_WRITE_FIXTURES").is_err() {
        return;
    }
    let mut json = serde_json::to_value(value).expect("contracts serialize");
    // The machine's own name stays out of the repository.
    anonymize(&mut json);
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let text = serde_json::to_string_pretty(&json).expect("JSON");
    std::fs::write(&path, format!("{text}\n")).expect("the fixture is written");
    println!("wrote {}", path.display());
}

fn anonymize(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, value) in map.iter_mut() {
                if key == "host" && value.is_string() {
                    *value = json!("worker-host");
                } else {
                    anonymize(value);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(anonymize),
        _ => {}
    }
}

fn assert_no_secrets(label: &str, value: &str) {
    for secret in SECRETS {
        assert!(!value.contains(secret), "{label} shows `{secret}…`");
    }
}

#[laravel::test(app = create)]
#[ignore = "needs PostgreSQL and the example binary; see the module docs"]
async fn a_killed_worker_leaves_an_interrupted_try_that_spinto_shows() {
    run(&["migrate:fresh", "--force", "-n"]);

    let worker_a = Worker::start("worker-a");
    let killed_pid = worker_a.pid();
    let started = run(&["demo:start", "--failures", "2", "--pack-seconds", "20"]);
    let words: Vec<&str> = started.split_whitespace().collect();
    let run_id = (*words
        .iter()
        .find(|word| word.len() == 36 && word.matches('-').count() == 4)
        .expect("a run ID"))
    .to_owned();
    let customer = words
        .last()
        .and_then(|word| word.trim_end_matches('.').parse::<i64>().ok())
        .expect("a customer ID");
    println!("run {run_id}, customer {customer}");

    eventually(60, "the run waits for approval", async || {
        detail(&run_id).await.run.activity == Activity::AwaitingResume
    })
    .await;
    run(&["demo:approve", &customer.to_string()]);

    eventually(120, "worker A builds the welcome pack", async || {
        count("side_effects", &run_id, "step", "build welcome pack").await >= 1
    })
    .await;
    eventually(10, "Spinto recorded the try's start", async || {
        count("spinto_observations", &run_id, "part", PACK).await >= 1
    })
    .await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    let during = detail(&run_id).await;
    keep_json("reader.during-pack.json", &during);
    // The pack has no row yet, but Spinto saw its try start.
    assert!(
        during
            .graph
            .frontier
            .label
            .starts_with("A worker is running build welcome pack (try 1)"),
        "{}",
        during.graph.frontier.label
    );
    worker_a.kill();
    println!("worker A killed with SIGKILL");
    let after_kill = detail(&run_id).await;
    keep_json("reader.after-kill.json", &after_kill);

    tokio::time::sleep(Duration::from_secs(3)).await;
    let worker_b = Worker::start("worker-b");
    let seen_pid = worker_b.pid();

    eventually(240, "the run completes", async || {
        detail(&run_id).await.run.status == RunStatus::Completed
    })
    .await;
    // Worker B flushes what it observed every two seconds.
    tokio::time::sleep(Duration::from_secs(4)).await;

    let reader = Reader::new();
    let done = detail(&run_id).await;
    keep_json("reader.run.json", &done);

    // The pack: the try worker A started and never finished, then the try the runtime counted.
    let pack = done
        .entries
        .iter()
        .find(|entry| entry.id == PACK)
        .expect("the pack entry");
    assert_eq!(pack.tries, 1, "the runtime counts one try");
    let tries: Vec<_> = pack
        .attempts
        .iter()
        .map(|attempt| (attempt.number, attempt.outcome, attempt.source))
        .collect();
    assert_eq!(
        tries,
        [
            (1, AttemptOutcome::Interrupted, Source::Observation),
            (1, AttemptOutcome::Succeeded, Source::Observation),
        ]
    );
    // Provisioning failed twice on purpose: both earlier tries now have their errors and times.
    let provision = done
        .entries
        .iter()
        .find(|entry| entry.id == "step:provision workspace")
        .expect("the provisioning entry");
    let outcomes: Vec<_> = provision
        .attempts
        .iter()
        .map(|attempt| attempt.outcome)
        .collect();
    assert_eq!(
        outcomes,
        [
            AttemptOutcome::Failed,
            AttemptOutcome::Failed,
            AttemptOutcome::Succeeded
        ]
    );
    for attempt in &provision.attempts[..2] {
        assert_eq!(attempt.source, Source::Observation);
        let Known::Value { value } = &attempt.error else {
            panic!("an observed failed try has its error: {attempt:?}")
        };
        assert!(value.first_line.contains("503"), "{}", value.first_line);
        assert!(matches!(attempt.finished_at, Known::Value { .. }));
    }
    assert!(
        done.timeline
            .iter()
            .any(|event| event.kind == TimelineKind::TryInterrupted
                && event.entry_id.as_deref() == Some(PACK))
    );
    let observed = done
        .evidence
        .iter()
        .find(|check| check.id == "observations")
        .expect("an observations check");
    assert_eq!(observed.outcome, CheckOutcome::Pass, "{}", observed.detail);

    // The attempt tree: the killed job attempt holds the interrupted try, the next attempt of the
    // same job holds the try that finished.
    let tree = reader
        .attempt_tree(&run_id)
        .await
        .expect("the tree is read")
        .expect("the run is known");
    keep_json("reader.attempt-tree.json", &tree);
    let pack_tries: Vec<(String, u32, Known<AttemptOutcome>)> = tree
        .job_attempts
        .iter()
        .filter_map(|group| group.attempt.as_value().map(|attempt| (attempt, group)))
        .flat_map(|(attempt, group)| {
            group.advances.iter().flat_map(move |advance| {
                advance
                    .tries
                    .iter()
                    .filter(|step| step.entry_id == PACK)
                    .map(move |step| (attempt.job.clone(), attempt.attempt, step.outcome.clone()))
            })
        })
        .collect();
    assert_eq!(pack_tries.len(), 2, "{pack_tries:?}");
    let (job, killed_attempt, _) = pack_tries[0].clone();
    assert_eq!(pack_tries[0].2, Known::value(AttemptOutcome::Interrupted));
    assert_eq!(pack_tries[1].0, job, "the same job ran the pack again");
    assert_eq!(pack_tries[1].1, killed_attempt + 1);
    assert_eq!(pack_tries[1].2, Known::value(AttemptOutcome::Succeeded));

    // The job's history: both attempts, the killed one never settled, both linked to the run.
    let history = reader
        .job(&job)
        .await
        .expect("read")
        .expect("the job was observed");
    keep_json("reader.job.json", &history);
    let killed = history
        .attempts
        .iter()
        .find(|attempt| attempt.attempt == killed_attempt)
        .expect("the killed attempt");
    assert!(matches!(killed.outcome, Known::Unknown { .. }));
    assert_eq!(killed.runs, [run_id.as_str()]);
    let finished = history
        .attempts
        .iter()
        .find(|attempt| attempt.attempt == killed_attempt + 1)
        .expect("the attempt that finished");
    assert_eq!(finished.outcome, Known::value("succeeded".to_owned()));
    let linked: Vec<u32> = history
        .runs
        .iter()
        .filter(|link| link.run_id == run_id)
        .map(|link| link.job_attempt)
        .collect();
    assert_eq!(linked, [killed_attempt, killed_attempt + 1]);
    assert!(
        tree.links
            .iter()
            .any(|link| link.job == job && link.job_attempt == killed_attempt)
    );

    // The killed worker missed its check-ins; the new one is seen.
    let workers = reader.workers().await.expect("the workers are read");
    keep_json("reader.workers.json", &workers);
    let liveness = |pid: u32| {
        workers
            .workers
            .iter()
            .find(|worker| worker.pid == pid)
            .map(|worker| worker.liveness)
    };
    assert_eq!(liveness(killed_pid), Some(WorkerLiveness::NotSeen));
    assert_eq!(liveness(seen_pid), Some(WorkerLiveness::Seen));

    let page = reader
        .job_attempts(&JobFilters {
            range: Some("1h".into()),
            ..JobFilters::default()
        })
        .await
        .expect("the job history is read");
    let throughput = reader
        .job_throughput("1h")
        .await
        .expect("throughput is read");
    keep_json("reader.job-attempts.json", &page);
    keep_json("reader.throughput.json", &throughput);
    assert!(page.items.iter().any(|attempt| attempt.job == job));
    assert!(throughput.attempts >= 4);
    assert!(throughput.by_outcome.contains_key("succeeded"));

    // The same records through the MCP server, redacted the same way.
    let envs = envs();
    let pairs: Vec<(&str, &str)> = envs
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let mut mcp = Stdio::start(&pairs);
    mcp.initialize();
    let step = mcp.call(
        "inspect_workflow_step",
        json!({ "run_id": run_id, "entry_id": PACK }),
    );
    let attempts = mcp.call("inspect_run_attempts", json!({ "run_id": run_id }));
    let job_answer = mcp.call("inspect_job", json!({ "job": job }));
    let workers_answer = mcp.call("list_queue_workers", json!({}));
    let jobs_answer = mcp.call("list_job_history", json!({ "range": "1h" }));
    for (name, answer) in [
        ("inspect_workflow_step", &step),
        ("inspect_run_attempts", &attempts),
        ("inspect_job", &job_answer),
        ("list_queue_workers", &workers_answer),
        ("list_job_history", &jobs_answer),
    ] {
        keep(&format!("mcp.{name}.txt"), text(answer));
        keep_json(&format!("mcp.{name}.json"), structured(answer));
        assert_no_secrets(name, &answer.to_string());
        assert_ne!(answer["isError"], json!(true), "{name}: {}", text(answer));
    }
    let mcp_pack = &structured(&step)["result"]["entry"]["attempts"];
    assert_eq!(mcp_pack, &serde_json::to_value(&pack.attempts).unwrap());
    assert!(
        text(&step).contains("interrupted (observation)"),
        "{}",
        text(&step)
    );
    assert_eq!(
        structured(&attempts)["result"]["jobAttempts"],
        serde_json::to_value(&tree.job_attempts).unwrap()
    );
    assert!(text(&workers_answer).contains(&format!("pid {killed_pid}")));
    assert!(text(&workers_answer).contains("not seen"));
    mcp.close();

    write_fixture("observations.run.json", &done);
    write_fixture("observations.attempt-tree.json", &tree);
    write_fixture("observations.job.json", &history);
    write_fixture("observations.workers.json", &workers);
    write_fixture("observations.job-attempts.json", &page);
    write_fixture("observations.throughput.json", &throughput);

    drop(worker_b);
}
