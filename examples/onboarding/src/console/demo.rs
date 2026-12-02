use laravel::console::{Console, command};
use laravel::db::{self, col};
use laravel::workflow::{self, Resumed};

use crate::models::Customer;
use crate::workflows::{Approval, OnboardCustomer, approval};

/// Create a customer and start onboarding them.
#[command("demo:start")]
pub async fn start(
    /// How many provisioning attempts fail before one succeeds.
    #[arg(long, default_value_t = 2)]
    failures: u32,
    /// How many seconds the welcome pack takes to build.
    #[arg(long, default_value_t = 20)]
    pack_seconds: u64,
    console: &mut Console,
) -> laravel::Result<()> {
    let customer = Customer::factory().create().await?;

    let run_id = OnboardCustomer {
        customer_id: customer.id,
        provisioning_failures: failures,
        welcome_pack_seconds: pack_seconds,
        billing_token: format!("tok_live_demo_{}_secret", customer.id),
    }
    .start()
    .attribute("customer", customer.id.to_string())
    .attribute("plan", customer.plan.clone())
    .await?;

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
