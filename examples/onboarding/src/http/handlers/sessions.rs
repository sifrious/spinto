use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::ValidRequest;
use laravel::view::View;

use crate::http::handlers::approvals;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
}

/// The login form. Spinto sends guests here, and they go back to the page they wanted after.
#[laravel::auth::page(login)]
pub async fn create() -> View {
    view("sessions.create", ())
}

/// Logs a user in, five failed tries a minute at most for each address and client.
pub async fn store(auth: Auth<User>, login: ValidRequest<Login>) -> laravel::Result<Redirect> {
    let limit = Limit::per_minute(5);
    let key = format!("login:{}|{}", login.email, login.request().ip());

    rate_limit::check(&key, limit).await??;

    if let Err(error) = auth.attempt(&login.email, &login.password).await {
        rate_limit::hit(&key, limit).await?;

        return Err(error);
    }

    rate_limit::clear(&key).await?;

    Ok(Redirect::intended(approvals::index, ()))
}

pub async fn destroy(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;

    Ok(Redirect::to("/login"))
}
