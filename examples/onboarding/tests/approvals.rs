//! The host's own approval page, which resumes waiting runs through a CSRF-protected form.

use app::models::{Customer, User};
use app::workflows::{OnboardCustomer, approval};
use laravel::testing::prelude::*;
use laravel::workflow;

async fn waiting_customer(app: &Application) -> laravel::Result<(Customer, laravel::workflow::RunId)> {
    let customer = Customer::factory().create().await?;
    let run = app
        .workflow(OnboardCustomer {
            customer_id: customer.id,
            provisioning_failures: 0,
            welcome_pack_seconds: 0,
            billing_token: format!("tok_live_demo_{}_secret", customer.id),
            cooling_off_seconds: 60,
            retry_backoff_seconds: 1,
        })
        .await;
    run.assert_waiting_for(approval(customer.id));

    Ok((customer, run.id()))
}

#[laravel::test]
async fn operators_see_who_is_waiting(app: Application) -> laravel::Result<()> {
    let operator = User::factory().operator().create().await?;
    let (customer, run) = waiting_customer(&app).await?;

    app.get("/approvals")
        .acting_as(&operator)
        .await
        .assert_ok()
        .assert_see(&customer.name)
        .assert_see(&run.to_string())
        .assert_see("_token")
        .assert_dont_see("tok_live_demo_");

    Ok(())
}

#[laravel::test]
async fn approving_resumes_the_run(app: Application) -> laravel::Result<()> {
    let operator = User::factory().operator().create().await?;
    let (customer, run) = waiting_customer(&app).await?;

    app.post(format!("/approvals/{}", customer.id))
        .acting_as(&operator)
        .form([("decision", "approve")])
        .await
        .assert_redirect_to("/approvals")
        .assert_session_has("status", format!("Your decision for {} is on its way.", customer.name));

    assert!(workflow::waiting_for(approval(customer.id)).await?.is_none());
    let info = workflow::find(run).await?.expect("the run exists");
    assert!(info.steps().iter().any(|step| step.name() == "provision workspace"));

    Ok(())
}

#[laravel::test]
async fn rejecting_needs_a_reason(app: Application) -> laravel::Result<()> {
    let operator = User::factory().operator().create().await?;
    let (customer, _) = waiting_customer(&app).await?;

    app.post(format!("/approvals/{}", customer.id))
        .acting_as(&operator)
        .from("/approvals")
        .form([("decision", "reject")])
        .await
        .assert_redirect_back_with_errors(&["reason"]);

    assert!(workflow::waiting_for(approval(customer.id)).await?.is_some());

    Ok(())
}

#[laravel::test]
async fn only_operators_may_decide(app: Application) -> laravel::Result<()> {
    let someone = User::factory().create().await?;
    let (customer, _) = waiting_customer(&app).await?;

    app.get("/approvals").acting_as(&someone).await.assert_forbidden();

    app.post(format!("/approvals/{}", customer.id))
        .acting_as(&someone)
        .form([("decision", "approve")])
        .await
        .assert_forbidden();

    app.post(format!("/approvals/{}", customer.id))
        .form([("decision", "approve")])
        .await
        .assert_redirect_to("/login");

    assert!(workflow::waiting_for(approval(customer.id)).await?.is_some());

    Ok(())
}

#[laravel::test]
async fn a_decision_posted_from_another_site_is_refused(app: Application) -> laravel::Result<()> {
    let operator = User::factory().operator().create().await?;
    let (customer, _) = waiting_customer(&app).await?;

    app.post(format!("/approvals/{}", customer.id))
        .acting_as(&operator)
        .header("sec-fetch-site", "cross-site")
        .form([("decision", "approve")])
        .await
        // `laravel-rust` 0.4 answers a CSRF token mismatch with 403 Forbidden, where 0.1 answered 419.
        .assert_status(403);

    assert!(workflow::waiting_for(approval(customer.id)).await?.is_some());

    Ok(())
}
