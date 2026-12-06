use std::future::Future;
use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::http::Request;

use crate::config::{MCP_TOKEN_MIN_LENGTH, SpintoConfig};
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
///
/// Spinto asks before every request, before it reads anything from the workflow store. When it
/// returns `false`, a guest's browser goes to the host's login page, if the host marked one with
/// `#[laravel::auth::page(login)]`, and every other request gets a `403`. An error fails the
/// request with a `500`, as an error in a policy does: it is never read as a yes.
pub trait Authorize: Send + Sync + 'static {
    fn authorize(&self, request: &Request) -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// Spinto's service provider. Without [`authorize`](Self::authorize), every request is refused.
pub struct Spinto {
    gate: Option<Arc<dyn dashboard::Gate>>,
    behaviors: Vec<crate::checks::Behavior>,
}

impl Spinto {
    #[must_use]
    pub fn new() -> Self {
        Self {
            gate: None,
            behaviors: Vec::new(),
        }
    }

    #[must_use]
    pub fn authorize(mut self, gate: impl Authorize) -> Self {
        self.gate = Some(Arc::new(dashboard::AuthorizeGate(gate)));
        self
    }

    /// Declares expected behaviors. Each run of a behavior's workflow shows the behavior's result
    /// beside the run's own status, which the result never changes. See [`crate::checks`].
    #[must_use]
    pub fn expect(mut self, behaviors: impl IntoIterator<Item = crate::checks::Behavior>) -> Self {
        self.behaviors.extend(behaviors);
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
        crate::checks::register(app, &self.behaviors);
        crate::mcp::register(app, &settings);
        crate::observations::register(app, &settings);
        crate::queues::register(app);
        app.discover(env!("CARGO_CRATE_NAME"));
    }

    /// Refuses to start with settings that could show more than intended, and warns about the
    /// ones that leave Spinto unusable or weakly protected.
    ///
    /// A missing [`Authorize`] only warns, in every environment. Spinto already refuses every
    /// request without one, so nothing can leak, and failing the boot would take the host's web
    /// server and queue workers down over a dashboard setting.
    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let settings = app.config().section::<SpintoConfig>();

        if !settings.enabled {
            return Ok(());
        }

        let problems = settings.problems();
        if !problems.is_empty() {
            return Err(laravel::abort_with(
                500,
                format!("Spinto can't start: {}.", problems.join("; ")),
            ));
        }

        if self.gate.is_none() {
            tracing::warn!(
                path = settings.path,
                "Spinto has no `Authorize`, so it refuses every request. Register one with \
                 `spinto::Spinto::new().authorize(..)` in `src/app.rs` to open the dashboard."
            );
        }

        if settings.mcp_token_is_weak() {
            tracing::warn!(
                minimum = MCP_TOKEN_MIN_LENGTH,
                "SPINTO_MCP_TOKEN is shorter than {MCP_TOKEN_MIN_LENGTH} characters. Use a long random token, \
                 such as one from `openssl rand -hex 32`."
            );
        }

        Ok(())
    }
}
