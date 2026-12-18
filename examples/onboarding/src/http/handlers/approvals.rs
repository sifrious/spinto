use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::view::View;
use laravel::workflow::{self, Resumed};
use serde::Serialize;

use crate::models::{Customer, CustomerPolicy, User};
use crate::workflows::{Approval, approval};

/// The customers whose onboarding waits for a person, newest first.
#[derive(Debug, Serialize)]
struct Waiting {
    customer: Customer,
    run_id: String,
    started_at: Timestamp,
}

#[laravel::input]
#[validate(authorize(CustomerPolicy::decide, route("customer")))]
pub struct Decide {
    #[validate(required, one_of(["approve", "reject"]))]
    decision: String,
    #[validate(required_if(decision, "reject"), max_length(200))]
    reason: Option<String>,
}

/// The approval queue: the host application's own page, not Spinto's.
#[laravel::auth::page(home)]
pub async fn index(user: Authenticated<User>) -> laravel::Result<View> {
    user.authorize(CustomerPolicy::review, ()).await?;

    let customers = Customer::query().order_by(Customer::id.desc()).limit(50).get().await?;

    let mut waiting = Vec::new();
    for customer in customers {
        if let Some(run) = workflow::waiting_for(approval(customer.id)).await? {
            waiting.push(Waiting {
                customer,
                run_id: run.id().to_string(),
                started_at: run.created_at(),
            });
        }
    }

    Ok(view(
        "approvals.index",
        data! {
            waiting,
            operator => user.email.clone(),
            spinto => laravel::config().section::<spinto::SpintoConfig>().path.clone(),
        },
    ))
}

/// Delivers a decision to the customer's waiting run. The form posts with the session's CSRF
/// token, and only operators may decide.
pub async fn update(
    user: Authenticated<User>,
    customer: Customer,
    Valid(input): Valid<Decide>,
) -> laravel::Result<Redirect> {
    let decision = match input.decision.as_str() {
        "reject" => Approval::Rejected {
            by: user.email.clone(),
            reason: input.reason.unwrap_or_default(),
        },
        _ => Approval::Approved { by: user.email.clone() },
    };

    let status = match workflow::resume(approval(customer.id), decision).await? {
        Resumed::NotFound => format!("No run is waiting for {} any more.", customer.name),
        _ => format!("Your decision for {} is on its way.", customer.name),
    };

    Ok(redirect!(index).with("status", status))
}
