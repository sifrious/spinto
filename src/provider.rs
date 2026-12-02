use std::future::Future;
use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::Request;

use crate::config::SpintoConfig;
use crate::dashboard;

/// Decides who may open Spinto. Implement it in the host application, where the user type lives:
///
/// ```ignore
/// struct SpintoAccess;
///
/// impl spinto::Authorize for SpintoAccess {
///     async fn authorize(&self, request: &Request) -> laravel::Result<bool> {
///         let user: Option<User> = request.user().await?;
///
///         Ok(user.is_some_and(|user| user.email == "ops@example.com"))
///     }
/// }
/// ```
pub trait Authorize: Send + Sync + 'static {
    fn authorize(&self, request: &Request) -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// Spinto's service provider. Without [`authorize`](Self::authorize), every request is refused.
pub struct Spinto {
    gate: Option<Arc<dyn dashboard::Gate>>,
}

impl Spinto {
    #[must_use]
    pub fn new() -> Self {
        Self { gate: None }
    }

    #[must_use]
    pub fn authorize(mut self, gate: impl Authorize) -> Self {
        self.gate = Some(Arc::new(dashboard::AuthorizeGate(gate)));
        self
    }
}

impl Default for Spinto {
    fn default() -> Self {
        Self::new()
    }
}

impl ServiceProvider for Spinto {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        let settings = app.config().section::<SpintoConfig>().clone();

        if !settings.enabled {
            return;
        }

        dashboard::register(app, &settings, self.gate.clone());
        crate::mcp::register(app, &settings);
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
