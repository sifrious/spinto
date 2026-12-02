//! Who may open Spinto in the demo: signed-in operators only. Guests are sent to log in.

use app::models::User;
use app::seeders::OPERATOR_EMAIL;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_are_sent_to_log_in_and_come_back_afterwards(app: Application) -> laravel::Result<()> {
    let operator = create!(User::factory().operator() { password: "correct horse battery" }).await?;

    let refused = app.get("/spinto/runs?status=failed").await;
    refused.assert_redirect_to("/login").assert_dont_see("spinto.v1");

    let login = app
        .post("/login")
        .with_cookies_from(&refused)
        .form([
            ("email", operator.email.as_str()),
            ("password", "correct horse battery"),
        ])
        .await;
    login
        .assert_redirect_contains("/spinto/runs?status=failed")
        .assert_authenticated_as(&operator);

    app.get("/spinto/runs?status=failed")
        .with_cookies_from(&login)
        .await
        .assert_ok()
        .assert_see(r#""component":"Runs\/Index""#)
        .assert_inertia()
        .has("spinto");

    Ok(())
}

#[laravel::test]
async fn a_guests_inertia_visit_becomes_a_full_visit_to_the_login_page(app: Application) {
    app.get("/spinto/waiting")
        .header("x-inertia", "true")
        .header("x-requested-with", "XMLHttpRequest")
        .await
        .assert_status(409)
        .assert_header_contains("x-inertia-location", "/login")
        .assert_dont_see("spinto.v1");
}

#[laravel::test]
async fn a_guests_json_request_is_refused(app: Application) {
    app.get("/spinto/runs")
        .header("accept", "application/json")
        .await
        .assert_forbidden()
        .assert_dont_see("spinto.v1");
}

#[laravel::test]
async fn signed_in_users_who_arent_operators_are_refused(app: Application) -> laravel::Result<()> {
    let customer_support = create!(User::factory() { email: "support@example.com" }).await?;
    let unverified = User::factory().operator().unverified().create().await?;

    for user in [&customer_support, &unverified] {
        app.get("/spinto")
            .acting_as(user)
            .await
            .assert_forbidden()
            .assert_dont_see("spinto.v1");

        app.get("/spinto")
            .acting_as(user)
            .header("x-inertia", "true")
            .header("x-requested-with", "XMLHttpRequest")
            .await
            .assert_forbidden();
    }

    Ok(())
}

#[laravel::test]
async fn operators_open_spinto(app: Application) -> laravel::Result<()> {
    let operator = User::factory().operator().create().await?;

    app.get("/spinto")
        .acting_as(&operator)
        .await
        .assert_ok()
        .assert_header("cache-control", "no-store, private")
        .assert_see(r#""component":"Overview""#)
        .assert_inertia()
        .equals("spinto.readOnly", true);

    Ok(())
}

fn with_spinto_open_outside_local() -> Application {
    app::testing::configure().with_env("SPINTO_DEMO_OPEN", "true").create()
}

#[laravel::test(app = with_spinto_open_outside_local)]
async fn the_screenshot_switch_does_nothing_outside_local(app: Application) {
    app.get("/spinto").await.assert_redirect_to("/login");
}

fn with_a_known_password() -> Application {
    app::testing::configure()
        .with_env("SPINTO_DEMO_PASSWORD", "a password from the environment")
        .create()
}

#[laravel::test(app = with_a_known_password)]
async fn the_seeder_creates_the_operator_with_the_password_from_the_environment(app: Application) {
    app.seed(app::seeders::operator).await;

    app.post("/login")
        .form([
            ("email", OPERATOR_EMAIL),
            ("password", "a password from the environment"),
        ])
        .await
        .assert_redirect_to("/approvals")
        .assert_authenticated();
}

#[laravel::test]
async fn wrong_passwords_are_refused_and_throttled(app: Application) -> laravel::Result<()> {
    let operator = User::factory().operator().create().await?;

    for _ in 0..5 {
        app.post("/login")
            .from("/login")
            .form([("email", operator.email.as_str()), ("password", "wrong")])
            .await
            .assert_redirect_back_with_errors(&["email"])
            .assert_guest();
    }

    app.post("/login")
        .from("/login")
        .form([("email", operator.email.as_str()), ("password", "password")])
        .await
        .assert_too_many_requests();

    Ok(())
}
