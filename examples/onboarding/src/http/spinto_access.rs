use laravel::http::Request;

use crate::models::User;

/// Who may open Spinto in the demo: signed-in users with an address the demo trusts.
pub struct SpintoAccess;

impl spinto::Authorize for SpintoAccess {
    async fn authorize(&self, request: &Request) -> laravel::Result<bool> {
        if laravel::config().app.env.is_local() && std::env::var("SPINTO_DEMO_OPEN").as_deref() == Ok("true") {
            return Ok(true);
        }

        let user: Option<User> = request.user().await?;

        Ok(user.is_some_and(|user| user.email.ends_with("@spinto.test")))
    }
}
