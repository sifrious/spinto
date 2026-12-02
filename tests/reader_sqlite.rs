//! The reader against the framework's own database store on SQLite, with runs advanced by the
//! framework's test harness, and against stores it can't list.

use std::path::PathBuf;

use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, AnyConnection};
use laravel::foundation::ApplicationBuilder;
use laravel::queue::Queueable;
use laravel::task;
use laravel::testing::{MakesConsoleRequests, RunsWorkflows};
use laravel::time::ToSpan;
use laravel::workflow::{self, Run, Token, workflow};
use spinto::SpintoConfig;
use spinto::checks::{Behavior, Verdict, evaluate};
use spinto::contracts::{
    Activity, AttemptOutcome, CheckOutcome, FrontierKind, Known, RunDetail, RunFilters, RunStatus,
    Source, TimelineKind, WaitState,
};
use spinto::workflows::{Reader, ReaderError};

mod schema {
    laravel::workflow::tables!();
}

/// A sign-up with parallel steps, an approval wait, a step that fails `failures` times, and a sleep.
#[derive(Queueable)]
struct SignUp {
    customer: i64,
    failures: u32,
    card_token: String,
}

fn approval(customer: i64) -> Token<bool> {
    Token::new(format!("signups.{customer}.approval"))
}

#[workflow(name = "tests.sign-up")]
impl SignUp {
    async fn handle(self, run: &Run) -> laravel::Result<String> {
        run.set_attribute("customer", self.customer.to_string());
        let account = run
            .step("create account", async {
                Ok(format!("acct_{}", self.customer))
            })
            .await?;
        task::try_join!(
            run.step("create billing profile", async {
                Ok(self.card_token.len())
            }),
            run.step("reserve subdomain", async { Ok(true) }),
        )?;

        let approved = run
            .wait_for(approval(self.customer))
            .timeout(7.days())
            .await?;
        if approved != Some(true) {
            return Ok("not approved".into());
        }

        let failures = self.failures;
        run.step("provision workspace", async move {
            let attempt = workflow::current_step().attempt();
            if attempt <= failures {
                return Err(laravel::Error::msg(format!(
                    "the provisioning API answered 503 on try {attempt}"
                )));
            }
            Ok(())
        })
        .tries(failures + 1)
        .backoff([1.minutes()])
        .await?;

        run.sleep(1.hours()).named("cooling-off period").await?;

        Ok(account)
    }
}

/// A SQLite database file that's deleted when the test ends.
struct Database(PathBuf);

impl Database {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "spinto-reader-{name}-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        Self(path)
    }

    fn url(&self) -> String {
        format!("sqlite://{}?mode=rwc", self.0.display())
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn configure(database: &Database) -> ApplicationBuilder {
    let url = database.url();
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("WORKFLOW_STORE", "database")
        .with_config(move |config, _| {
            config.database.default = "primary".into();
            config
                .database
                .connections
                .insert("primary".into(), ConnectionConfig::new(url));
        })
}

async fn migrate(connection: &AnyConnection) -> laravel::Result<()> {
    connection.transaction(schema::migrate).await
}

fn ids(page: &spinto::contracts::Paginated<spinto::contracts::RunSummary>) -> Vec<String> {
    page.items.iter().map(|run| run.id.clone()).collect()
}

#[laravel::test]
async fn the_reader_follows_runs_the_database_store_keeps() {
    let database = Database::new("store");
    let app = configure(&database).create();
    app.scope(async || migrate(&db::default_connection()?).await)
        .await
        .unwrap();

    let run = app
        .workflow(SignUp {
            customer: 7,
            failures: 1,
            card_token: "tok_live_abcdef_7".into(),
        })
        .await;
    run.assert_waiting_for("signups.7.approval");
    let id = run.id().to_string();

    let waiting = app
        .scope(async || Reader::new().run(&id).await)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(waiting.run.activity, Activity::AwaitingResume);
    assert_eq!(waiting.run.waiting_for, ["signups.7.approval"]);
    assert_eq!(waiting.waits.len(), 1);
    assert_eq!(waiting.waits[0].state, WaitState::Waiting);
    assert_eq!(waiting.graph.frontier.kind, FrontierKind::Suspended);
    let check = |id: &str| {
        waiting
            .evidence
            .iter()
            .find(|check| check.id == id)
            .unwrap()
            .clone()
    };
    assert_eq!(
        check("runtime-agreement").outcome,
        CheckOutcome::Pass,
        "{}",
        check("runtime-agreement").detail
    );
    assert_eq!(
        check("schema").outcome,
        CheckOutcome::Pass,
        "{}",
        check("schema").detail
    );
    let Known::Value { value: input } = &waiting.input else {
        panic!("the input is shown")
    };
    assert_eq!(input.json["card_token"], "[redacted]");
    assert_eq!(input.redacted_paths, ["/card_token"]);
    let billing = waiting
        .entries
        .iter()
        .find(|entry| entry.name == "create billing profile")
        .unwrap();
    let subdomain = waiting
        .entries
        .iter()
        .find(|entry| entry.name == "reserve subdomain")
        .unwrap();
    assert_eq!(billing.provenance.source, Source::WorkflowStore);
    assert_eq!(billing.provenance.table.as_deref(), Some("workflow_steps"));
    let column = |id: &str| {
        waiting
            .graph
            .nodes
            .iter()
            .find(|node| node.id == id)
            .unwrap()
            .column
    };
    // The harness runs `try_join!` branches one after the other, so they overlap only when the
    // clock didn't move between them; either way the graph follows the stored times.
    let overlapped = subdomain.started_at < billing.finished_at.as_value().copied().unwrap();
    assert_eq!(column(&billing.id) == column(&subdomain.id), overlapped);

    run.resume(approval(7), true).await;
    run.assert_retrying("provision workspace");
    let retrying = app
        .scope(async || Reader::new().run(&id).await)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(retrying.run.activity, Activity::RetryScheduled);
    let provision = retrying
        .entries
        .iter()
        .find(|entry| entry.name == "provision workspace")
        .unwrap();
    assert_eq!(
        provision.attempts[0].outcome,
        AttemptOutcome::FailedWillRetry
    );
    assert!(
        retrying
            .timeline
            .iter()
            .any(|event| event.kind == TimelineKind::Scheduled
                && event.label == "Retry provision workspace (try 2)")
    );
    let resumed = &retrying.waits[0];
    assert_eq!(resumed.state, WaitState::Resumed);

    app.travel(1.minutes());
    run.advance().await;
    run.assert_sleeping();
    let sleeping = app
        .scope(async || Reader::new().run(&id).await)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(sleeping.run.activity, Activity::Sleeping);
    assert_eq!(
        sleeping
            .run
            .current_entry
            .as_value()
            .map(|entry| entry.id.as_str()),
        Some("sleep:cooling-off period")
    );

    app.travel(1.hours());
    run.advance().await;
    run.assert_completed_with("acct_7");
    let done = app
        .scope(async || Reader::new().run(&id).await)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(done.run.status, RunStatus::Completed);
    assert!(done.run.duration_is_final);
    let info = run.info().unwrap();
    assert_eq!(done.entries.len(), info.steps().len());
    for (entry, step) in done.entries.iter().zip(info.steps()) {
        assert_eq!(entry.name, step.name());
        assert_eq!(entry.tries, step.tries());
        assert_eq!(entry.started_at, step.started_at());
        assert_eq!(entry.finished_at.as_value().copied(), step.finished_at());
    }
    let provision = done
        .entries
        .iter()
        .find(|entry| entry.name == "provision workspace")
        .unwrap();
    let outcomes: Vec<_> = provision
        .attempts
        .iter()
        .map(|attempt| attempt.outcome)
        .collect();
    assert_eq!(
        outcomes,
        [AttemptOutcome::Failed, AttemptOutcome::Succeeded]
    );
    assert_eq!(
        done.timeline.last().unwrap().kind,
        TimelineKind::RunCompleted
    );

    // A second run, still waiting, for the lists.
    let other = app
        .workflow(SignUp {
            customer: 8,
            failures: 0,
            card_token: "tok_live_abcdef_8".into(),
        })
        .await;
    let other_id = other.id().to_string();

    let (page, waiting, failures, by_attribute, overview, definitions) = app
        .scope(async || {
            let reader = Reader::new();
            (
                reader.runs(&RunFilters::default()).await.unwrap(),
                reader.waiting(&RunFilters::default()).await.unwrap(),
                reader.failures(&RunFilters::default()).await.unwrap(),
                reader
                    .runs(&RunFilters {
                        attribute: Some("customer=7".into()),
                        ..RunFilters::default()
                    })
                    .await
                    .unwrap(),
                reader.overview("all").await.unwrap(),
                reader.definitions().await.unwrap(),
            )
        })
        .await;
    assert_eq!(ids(&page), [other_id.clone(), id.clone()]);
    assert_eq!(page.total, Known::value(2));
    assert_eq!(ids(&waiting), [other_id]);
    assert!(failures.items.is_empty());
    assert_eq!(ids(&by_attribute), [id]);
    assert_eq!(overview.created_by_status["completed"], 1);
    assert_eq!(overview.created_by_status["waiting"], 1);
    assert_eq!(overview.durations.count, 1);
    assert_eq!(overview.since, Known::None);
    assert_eq!(definitions[0].name, "tests.sign-up");
    assert_eq!(definitions[0].observed_entries[0], "create account");
}

#[laravel::test]
async fn hidden_payloads_show_nothing() {
    let database = Database::new("hidden");
    let app = configure(&database)
        .with_config(|config, _| {
            config.set(SpintoConfig {
                path: "/spinto".into(),
                enabled: true,
                payloads: "hidden".into(),
                redact_keys: Vec::new(),
                payload_limit: 65_536,
                poll_seconds: 5,
                mcp_token: None,
                ..SpintoConfig::default()
            });
        })
        .create();
    app.scope(async || migrate(&db::default_connection()?).await)
        .await
        .unwrap();
    let run = app
        .workflow(SignUp {
            customer: 9,
            failures: 0,
            card_token: "tok_live_abcdef_9".into(),
        })
        .await;
    let id = run.id().to_string();

    let (detail, capabilities) = app
        .scope(async || {
            let reader = Reader::new();
            (
                reader.run(&id).await.unwrap().unwrap(),
                reader.capabilities().await.unwrap(),
            )
        })
        .await;
    assert!(matches!(detail.input, Known::Redacted { .. }));
    for entry in &detail.entries {
        if entry.kind_raw == "step" {
            assert!(
                matches!(entry.output, Known::Redacted { .. }),
                "{}: {:?}",
                entry.id,
                entry.output
            );
        } else {
            // The approval wait has no value yet, so there's nothing to hide.
            assert_eq!(entry.output, Known::NotYet, "{}", entry.id);
        }
    }
    assert_eq!(capabilities.payloads, "hidden");
}

#[laravel::test]
async fn missing_tables_are_reported_rather_than_crashing() {
    let database = Database::new("missing");
    let app = configure(&database).create();

    let (capabilities, runs, run) = app
        .scope(async || {
            let reader = Reader::new();
            (
                reader.capabilities().await.unwrap(),
                reader.runs(&RunFilters::default()).await,
                reader.run("01a234c7-65e3-7c96-8b40-f1ee6d1bd59e").await,
            )
        })
        .await;
    assert_eq!(capabilities.schema.outcome, CheckOutcome::Fail);
    assert!(
        capabilities
            .schema
            .missing
            .contains(&"workflow_runs.status".to_owned())
    );
    assert!(capabilities.schema.detail.contains("workflow_runs"));
    for error in [runs.unwrap_err(), run.unwrap_err()] {
        let Some(ReaderError::Schema { missing }) = error.downcast_ref::<ReaderError>() else {
            panic!("a schema error: {error}")
        };
        assert!(missing.contains(&"workflow_steps.tries".to_owned()));
    }
}

#[laravel::test]
async fn a_memory_store_cant_be_listed_but_one_run_can_be_read() {
    let database = Database::new("memory");
    let app = configure(&database)
        .with_env("WORKFLOW_STORE", "memory")
        .with_providers(|providers| {
            providers.add(spinto::Spinto::new());
        })
        .create();
    app.command("migrate").await.assert_exit_code(0);
    let run = app
        .workflow(SignUp {
            customer: 5,
            failures: 0,
            card_token: "tok_live_abcdef_5".into(),
        })
        .await;
    let id = run.id().to_string();

    let (capabilities, runs, detail, invalid) = app
        .scope(async || {
            let reader = Reader::new();
            (
                reader.capabilities().await.unwrap(),
                reader.runs(&RunFilters::default()).await,
                reader.run(&id).await.unwrap(),
                reader.run("not a run id").await.unwrap(),
            )
        })
        .await;
    assert!(matches!(capabilities.listing, Known::Unsupported { .. }));
    assert_eq!(capabilities.store.driver, "memory");
    let error = runs.unwrap_err();
    assert_eq!(error.status(), laravel::http::StatusCode::NOT_IMPLEMENTED);
    assert!(matches!(
        error.downcast_ref::<ReaderError>(),
        Some(ReaderError::ListingUnsupported { driver, .. }) if driver == "memory"
    ));
    assert!(invalid.is_none());

    let detail = detail.expect("the runtime has the run");
    // The runtime lists a token the run waits for whether or not its value arrived.
    assert_eq!(detail.run.activity, Activity::Unknown);
    assert_eq!(detail.run.waiting_for.len(), 1);
    assert_eq!(detail.waits[0].state, WaitState::Unknown);
    assert_eq!(detail.run.provenance.source, Source::RuntimeApi);
    assert_eq!(detail.run.provenance.table, None);
    assert!(matches!(
        detail.input,
        Known::Unsupported { .. } | Known::Unavailable { .. }
    ));
    let agreement = detail
        .evidence
        .iter()
        .find(|check| check.id == "runtime-agreement")
        .unwrap();
    assert_eq!(agreement.outcome, CheckOutcome::NotRun);

    // It returns every entry and no token, so a result stands when it names the entries it's from.
    let claims = |detail: &RunDetail| Known::value(detail.waits.len().to_string());
    let behaviors = [
        Behavior::new("tests.sign-up", "it tried once", move |detail| {
            Verdict::new(CheckOutcome::Pass, "1", Known::value("1".into()))
                .compared(&detail.entries[0])
        }),
        Behavior::new("tests.sign-up", "it claims one token", move |detail| {
            Verdict::new(CheckOutcome::Pass, "1", claims(detail))
        }),
    ];
    let checks = evaluate(&behaviors, &detail);
    let outcomes: Vec<CheckOutcome> = checks.iter().map(|check| check.outcome).collect();
    assert_eq!(outcomes, [CheckOutcome::Pass, CheckOutcome::Blocked]);
    assert!(
        checks[1].detail.contains("doesn't return"),
        "{}",
        checks[1].detail
    );
}
