//! The dashboard's HTTP side: routes, the access gate, the Inertia root view, and page handlers.

mod gate;
mod handlers;
mod inertia;

use std::sync::Arc;

use laravel::container::Registrar;

pub use self::gate::{AuthorizeGate, Gate, SpintoGate};
#[cfg(feature = "mcp")]
pub(crate) use self::inertia::security_headers;
use crate::config::SpintoConfig;

/// Registers the dashboard's routes. Every route is a `GET` (Spinto changes nothing), and each one
/// runs, in order: the security headers, the host's gate, then Spinto's own Inertia middleware.
pub fn register(app: &mut Registrar, settings: &SpintoConfig, gate: Option<Arc<dyn Gate>>) {
    app.instance(SpintoGate(gate));
    app.routing().assets("spinto", laravel::embed!("dist"));

    let path = settings.path.trim_end_matches('/').to_owned();

    app.routing().web(move |route| {
        route
            .prefix(&path)
            .middleware(inertia::security_headers)
            .middleware(gate::authorize_spinto)
            .middleware(laravel::inertia::middleware(inertia::SpintoInertia))
            .group(handlers::routes);
    });
}
