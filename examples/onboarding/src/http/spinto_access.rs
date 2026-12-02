use std::sync::Once;

use laravel::http::Request;

use crate::config::demo::Demo;
use crate::models::User;

/// Who may open Spinto in the demo: signed-in operators (verified `@spinto.test` addresses).
///
/// `SPINTO_DEMO_OPEN=true` opens it to everyone while `APP_ENV` is `local`, for screenshots. It
/// has no effect in any other environment.
pub struct SpintoAccess;

impl spinto::Authorize for SpintoAccess {
    async fn authorize(&self, request: &Request) -> laravel::Result<bool> {
        if open_for_screenshots() {
            return Ok(true);
        }

        let user: Option<User> = request.user().await?;

        Ok(user.is_some_and(|user| user.is_operator()))
    }
}

fn open_for_screenshots() -> bool {
    static WARNING: Once = Once::new();

    let config = laravel::config();
    let open = config.app.env.is_local() && config.section::<Demo>().open_spinto;

    if open {
        WARNING.call_once(|| {
            tracing::warn!("SPINTO_DEMO_OPEN is on: Spinto is open to everyone who can reach this server.");
        });
    }

    open
}
