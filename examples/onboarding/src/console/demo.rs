use std::time::{Duration, Instant};

use laravel::console::{Console, command};
use laravel::db::{self, col};
use laravel::model::{create, update};
use laravel::workflow::store::EntryStatus;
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
    let hour = 60 * 60;

    console.info("Starting the demo scenario. Keep `queue:work` running while it does.");

    let scenarios = [
        (
            DemoRun {
                failures: 1,
                ..quick.clone()
            },
            Decision::Approve,
            Target::Completed,
        ),
        (quick.clone(), Decision::None, Target::WaitingForApproval),
        (
            DemoRun {
                cooling_off_seconds: 6 * hour,
                ..quick.clone()
            },
            Decision::Approve,
            Target::Sleeping,
        ),
        (
            DemoRun {
                failures: 5,
                retry_backoff_seconds: hour,
                ..quick.clone()
            },
            Decision::Approve,
            Target::Retrying,
        ),
        (
            DemoRun {
                fail_hard: true,
                ..quick.clone()
            },
            Decision::Approve,
            Target::FailedForGood,
        ),
        (quick.clone(), Decision::Reject, Target::Rejected),
        (quick.clone(), Decision::Cancel, Target::Cancelled),
        (
            DemoRun {
                purge: true,
                ..quick.clone()
            },
            Decision::Approve,
            Target::Purged,
        ),
    ];

    let mut summary = Vec::new();
    let mut missed = 0;

    for (run, decision, target) in scenarios {
        let (run_id, customer) = run.start().await?;
        let reached = drive(run_id, customer.id, decision, target, timeout).await?;

        let status = match &reached {
            Some(info) => describe(info),
            None => {
                missed += 1;
                let now = workflow::find(run_id)
                    .await?
                    .map(|info| describe(&info))
                    .unwrap_or_default();
                format!("NOT REACHED, still {now}")
            }
        };

        summary.push([
            target.label().to_owned(),
            run_id.to_string(),
            customer.id.to_string(),
            status,
        ]);
    }

    console.table(["Meant to show", "Run", "Customer", "Status now"], summary);

    if missed > 0 {
        console.error(format!(
            "{missed} runs didn't reach their state in time. Is `queue:work` running?"
        ));

        return Ok(1);
    }

    console.success("Every state is in the store. Open Spinto to see them.");

    Ok(0)
}

/// What the scenario does once a run asks for approval.
#[derive(Debug, Clone, Copy)]
enum Decision {
    None,
    Approve,
    Reject,
    Cancel,
}

/// The state a scenario run is left in.
#[derive(Debug, Clone, Copy)]
enum Target {
    Completed,
    WaitingForApproval,
    Sleeping,
    Retrying,
    FailedForGood,
    Rejected,
    Cancelled,
    Purged,
}

impl Target {
    const fn label(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::WaitingForApproval => "waiting for approval",
            Self::Sleeping => "sleeping",
            Self::Retrying => "waiting to retry",
            Self::FailedForGood => "failed for good",
            Self::Rejected => "rejected",
            Self::Cancelled => "cancelled",
            Self::Purged => "purged",
        }
    }

    fn reached(self, info: &RunInfo) -> bool {
        let pending = |name: &str| {
            info.steps()
                .iter()
                .any(|step| step.name() == name && step.status() == EntryStatus::Pending)
        };

        match self {
            Self::Completed => info.status() == Status::Completed && !info.purged(),
            Self::WaitingForApproval => info.status() == Status::Waiting && info.waiting_for().next().is_some(),
            Self::Sleeping => info.status() == Status::Waiting && pending("cooling-off period"),
            Self::Retrying => info.status() == Status::Waiting && pending("provision workspace"),
            Self::FailedForGood => info.status() == Status::Failed,
            Self::Rejected => {
                info.status() == Status::Completed && info.steps().iter().any(|step| step.name() == "notify rejection")
            }
            Self::Cancelled => info.status() == Status::Cancelled,
            Self::Purged => info.status() == Status::Completed && info.purged(),
        }
    }
}

/// Waits for the run to ask for approval, makes the scenario's decision, and waits for the run to
/// reach its target state.
async fn drive(
    run_id: RunId,
    customer: i64,
    decision: Decision,
    target: Target,
    timeout: Duration,
) -> laravel::Result<Option<RunInfo>> {
    let asked = poll(timeout, || async {
        Ok(workflow::waiting_for(approval(customer)).await?.is_some())
    })
    .await?;
    if !asked {
        return Ok(None);
    }

    let by = "ops@spinto.test".to_owned();
    match decision {
        Decision::None => {}
        Decision::Approve => {
            workflow::resume(approval(customer), Approval::Approved { by }).await?;
        }
        Decision::Reject => {
            let reason = "the company registration number didn't check out".to_owned();
            workflow::resume(approval(customer), Approval::Rejected { by, reason }).await?;
        }
        Decision::Cancel => {
            workflow::cancel(run_id)
                .reason("the customer withdrew before approval")
                .await?;
        }
    }

    let reached = poll(timeout, || async {
        Ok(workflow::find(run_id).await?.is_some_and(|info| target.reached(&info)))
    })
    .await?;

    if !reached {
        return Ok(None);
    }

    workflow::find(run_id).await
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
        .find(|step| step.status() == EntryStatus::Pending)
        .map(|step| format!(" at {}", step.name()))
        .unwrap_or_default();
    let purged = if info.purged() { ", data purged" } else { "" };

    format!("{status}{pending}{purged}")
}

/// Print what Spinto's reader makes of a run, as `spinto.v1` JSON, so the verification scripts can
/// compare it with the rows. Exits 2 when the reader finds no such run and 3 when the reader fails.
#[command("demo:reader")]
pub async fn reader(
    /// The run's ID.
    run: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    match spinto::workflows::Reader::new().run(&run).await {
        Ok(Some(detail)) => {
            console.line(serde_json::to_string(&detail).map_err(|error| laravel::Error::msg(error.to_string()))?);

            Ok(0)
        }
        Ok(None) => {
            console.error(format!("The reader found no run {run}."));

            Ok(2)
        }
        Err(error) => {
            console.error(format!("The reader failed: {error}"));

            Ok(3)
        }
    }
}
