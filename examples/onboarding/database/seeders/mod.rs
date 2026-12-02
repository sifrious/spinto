use laravel::db::seeder;
use laravel::model::create;

use crate::config::demo::Demo;
use crate::models::User;

/// The address of the demo's operator, who may approve customers and open Spinto.
pub const OPERATOR_EMAIL: &str = "ops@spinto.test";

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    operator().await?;

    Ok(())
}

/// Creates `ops@spinto.test`, or resets their password. The password is `SPINTO_DEMO_PASSWORD`
/// when it is set, and a new random one, printed once, when it isn't.
#[seeder]
pub async fn operator() -> laravel::Result<()> {
    let configured = laravel::config()
        .section::<Demo>()
        .password
        .clone()
        .filter(|password| !password.is_empty());
    let password = configured.clone().unwrap_or_else(|| laravel::str::random(20));

    User::query().filter(User::email.eq(OPERATOR_EMAIL)).delete().await?;

    create!(User::factory() {
        name: "Demo Operator",
        email: OPERATOR_EMAIL,
        password: password.as_str(),
    })
    .await?;

    if configured.is_some() {
        println!("Log in as {OPERATOR_EMAIL} with the password in SPINTO_DEMO_PASSWORD.");
    } else {
        println!("Log in as {OPERATOR_EMAIL} with the password {password}");
    }

    Ok(())
}
