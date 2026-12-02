use std::time::{Duration, Instant};

use laravel::console::{Console, command};
use laravel::db::{self, col};
use laravel::model::{create, update};
use laravel::workflow::{self, Resumed, RunId, RunInfo, Status};

use crate::models::Customer;
use crate::workflows::{Approval, OnboardCustomer, SUSPENDED_PLAN, approval};

/// How a demo run is started.
#[derive(Debug, Clone)]
pub struct DemoRun {
    pub failures: u32,
    pub pack_seconds: u64,
    pub cooling_off_seconds: i64,
    pub retry_backoff_seconds: i64,
    /// The provisioning API refuses the customer for good, until `demo:reinstate`.
    pub fail_hard: bool,
    /// Wipe the run's input, outputs and errors once it ends.
    pub purge: bool,
}

impl Default for DemoRun {
    fn default() -> Self {
        Self {
            failures: 2,
            pack_seconds: 20,
            cooling_off_seconds: 10,
            retry_backoff_seconds: 5,
            fail_hard: false,
            purge: false,
        }
    }
}

impl DemoRun {
    /// Creates a customer and starts onboarding them.
    pub async fn start(&self) -> laravel::Result<(RunId, Customer)> {
        let plan = if self.fail_hard { SUSPENDED_PLAN } else { "team" };
        let customer = create!(Customer::factory() { plan: plan }).await?;

        let mut start = OnboardCustomer {
            customer_id: customer.id,
            provisioning_failures: self.failures,
            welcome_pack_seconds: self.pack_seconds,
            billing_token: format!("tok_live_demo_{}_secret", customer.id),
            cooling_off_seconds: self.cooling_off_seconds,
            retry_backoff_seconds: self.retry_backoff_seconds,
        }
        .start()
        .attribute("customer", customer.id.to_string())
        .attribute("plan", customer.plan.clone());

        if self.purge {
            start = start.purge_when_finished();
        }

        Ok((start.await?, customer))
    }
}

/// Create a customer and start onboarding them.
#[command("demo:start")]
pub async fn start(
    /// How many provisioning attempts fail before one succeeds.
    #[arg(long, default_value_t = 2)]
    failures: u32,
    /// How many seconds the welcome pack takes to build.
    #[arg(long, default_value_t = 20)]
    pack_seconds: u64,
    /// How many seconds the cooling-off sleep lasts.
    #[arg(long, default_value_t = 10)]
    cooling_off: i64,
    /// The first provisioning backoff in seconds; the second is twice as long.
    #[arg(long, default_value_t = 5)]
    retry_backoff: i64,
    /// Suspend the customer, so provisioning fails for good until `demo:reinstate`.
    #[arg(long)]
    fail_hard: bool,
    /// Wipe the run's input, outputs and errors once it ends.
    #[arg(long)]
    purge: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let run = DemoRun {
        failures,
        pack_seconds,
        cooling_off_seconds: cooling_off,
        retry_backoff_seconds: retry_backoff,
        fail_hard,
        purge,
    };
    let (run_id, customer) = run.start().await?;

    console.success(format!("Started run {run_id} for customer {}.", customer.id));

    Ok(())
}

/// Approve or reject a customer who is waiting for approval.
#[command("demo:approve")]
pub async fn approve(
    /// The customer's ID.
    customer: i64,
    /// Reject the customer instead.
    #[arg(long)]
    reject: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let decision = if reject {
        Approval::Rejected {
            by: "demo".into(),
            reason: "failed the demo's checks".into(),
        }
    } else {
        Approval::Approved { by: "demo".into() }
    };

    match workflow::resume(approval(customer), decision).await? {
        Resumed::NotFound => {
            console.error(format!("No run is waiting for customer {customer}."));

            Ok(1)
        }
        _ => {
            console.success(format!("Delivered the decision for customer {customer}."));

            Ok(0)
        }
    }
}

/// Lift a customer's suspension, so `workflow:retry` can provision them.
#[command("demo:reinstate")]
pub async fn reinstate(
    /// The customer's ID.
    customer: i64,
    console: &mut Console,
) -> laravel::Result<()> {
    let mut customer = Customer::find_or_fail(customer).await?;
    update!(customer { plan: "team" }).await?;

    console.success(format!(
        "Customer {} is on the team plan again. Retry their run with `workflow:retry <run-id>`.",
        customer.id
    ));

    Ok(())
}

/// Count how many times each step's side effect ran for a run.
#[command("demo:effects")]
pub async fn effects(
    /// The run's ID.
    run: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let rows: Vec<(String, i64)> = db::table("side_effects")
        .filter(col("run_id").eq(run.as_str()))
        .select(["step", "attempt"])
        .order_by("id")
        .get()
        .await?;

    for (step, attempt) in rows {
        console.line(format!("{step}\tattempt {attempt}"));
    }

    Ok(())
}

/// Start one run in every state the dashboard shows: completed, waiting for approval, sleeping,
/// waiting to retry, failed for good, rejected, cancelled and purged. Needs a queue worker.
#[command("demo:scenario")]
pub async fn scenario(
    /// How many seconds to wait for each run to reach the state it is meant to show.
    #[arg(long, default_value_t = 120)]
    timeout: u64,
    console: &mut Console,
) -> laravel::Result<u8> {
    let timeout = Duration::from_secs(timeout);
    let quick = DemoRun {
        failures: 0,
        pack_seconds: 1,
        cooling_off_seconds: 1,
        retry_backoff_seconds: 1,
        ..DemoRun::default()
    };

    console.info("Starting the demo scenario. Keep `queue:work` running while it does.");

    let mut summary = Vec::new();
    let mut failed = false;

    for (label, run, next) in [
        (
            "completed",
            DemoRun {
                failures: 1,
                ..quick.clone()
            },
            Next::Approve,
        ),
        ("waiting for approval", quick.clone(), Next::Leave),
        (
            "sleeping",
            DemoRun {
                cooling_off_seconds: 6 * 60 * 60,
                ..quick.clone()
            },
            Next::Approve,
        ),
        (
            "waiting to retry",
            DemoRun {
                failures: 5,
                retry_backoff_seconds: 60 * 60,
                ..quick.clone()
            },
            Next::Approve,
        ),
        (
            "failed for good",
            DemoRun {
                fail_hard: true,
                ..quick.clone()
            },
            Next::Approve,
        ),
        ("rejected", quick.clone(), Next::Reject),
        ("cancelled", quick.clone(), Next::Cancel),
        (
            "purged",
            DemoRun {
                purge: true,
                ..quick.clone()
            },
            Next::Approve,
        ),
    ] {
        let (run_id, customer) = run.start().await?;
        let reached = drive(run_id, customer.id, next, timeout).await?;

        match reached {
            Some(info) => {
                summary.push([
                    label.to_owned(),
                    run_id.to_string(),
                    customer.id.to_string(),
                    describe(&info),
                ]);
            }
            None => {
                failed = true;
                summary.push([
                    label.to_owned(),
                    run_id.to_string(),
                    customer.id.to_string(),
                    "timed out: is a worker running?".to_owned(),
                ]);
            }
        }
    }

    console.table(["Meant to show", "Run", "Customer", "Status now"], summary);

    if failed {
        console.error("Some runs didn't get there in time. Start `queue:work` and run the scenario again.");

        return Ok(1);
    }

    console.success("Every state is in the store. Open Spinto to see them.");

    Ok(0)
}

#[derive(Debug, Clone, Copy)]
enum Next {
    Leave,
    Approve,
    Reject,
    Cancel,
}

/// Waits for the run to ask for approval, does what the scenario wants with it, and waits for
/// the run to settle in the state it is meant to show.
async fn drive(run_id: RunId, customer: i64, next: Next, timeout: Duration) -> laravel::Result<Option<RunInfo>> {
    let waiting = poll(timeout, || async {
        Ok(workflow::waiting_for(approval(customer)).await?.is_some())
    })
    .await?;
    if !waiting {
        return Ok(None);
    }

    match next {
        Next::Leave => {}
        Next::Approve => {
            workflow::resume(
                approval(customer),
                Approval::Approved {
                    by: "ops@spinto.test".into(),
                },
            )
            .await?;
        }
        Next::Reject => {
            let reason = "the company registration number didn't check out".to_owned();
            workflow::resume(
                approval(customer),
                Approval::Rejected {
                    by: "ops@spinto.test".into(),
                    reason,
                },
            )
            .await?;
        }
        Next::Cancel => {
            workflow::cancel(run_id)
                .reason("the customer withdrew before approval")
                .await?;
        }
    }

    let settled = poll(timeout, || async {
        let Some(info) = workflow::find(run_id).await? else {
            return Ok(false);
        };

        Ok(match next {
            Next::Leave | Next::Cancel => matches!(info.status(), Status::Waiting | Status::Cancelled),
            Next::Approve | Next::Reject => {
                matches!(info.status(), Status::Completed | Status::Failed | Status::Cancelled)
                    || (info.status() == Status::Waiting && waiting_after_approval(&info))
            }
        })
    })
    .await?;

    if !settled {
        return Ok(None);
    }

    workflow::find(run_id).await
}

/// Whether a run that was approved is now suspended on its own: asleep, or waiting to try again.
fn waiting_after_approval(info: &RunInfo) -> bool {
    info.steps()
        .iter()
        .any(|step| step.name() == "cooling-off period" || (step.name() == "provision workspace" && step.tries() > 0))
}

async fn poll<F, Fut>(timeout: Duration, mut check: F) -> laravel::Result<bool>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = laravel::Result<bool>>,
{
    let started = Instant::now();

    while started.elapsed() < timeout {
        if check().await? {
            return Ok(true);
        }

        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    Ok(false)
}

fn describe(info: &RunInfo) -> String {
    let status = format!("{:?}", info.status()).to_lowercase();
    let pending = info
        .steps()
        .iter()
        .rev()
        .find(|step| step.finished_at().is_none())
        .map(|step| format!(" at {}", step.name()))
        .unwrap_or_default();
    let purged = if info.purged() { ", data purged" } else { "" };

    format!("{status}{pending}{purged}")
}
