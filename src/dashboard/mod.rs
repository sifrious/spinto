//! The dashboard's HTTP side: routes, the access gate, the Inertia root view, and page handlers.

mod gate;
mod handlers;
mod inertia;

use std::sync::Arc;

use laravel::container::Registrar;

pub use self::gate::{AuthorizeGate, Gate, SpintoGate};
use crate::config::SpintoConfig;

pub fn register(app: &mut Registrar, settings: &SpintoConfig, gate: Option<Arc<dyn Gate>>) {
    app.instance(SpintoGate(gate));
    app.routing().assets("spinto", laravel::embed!("dist"));

    let path = settings.path.trim_end_matches('/').to_owned();

    app.routing().web(move |route| {
        route
            .prefix(&path)
            .middleware(gate::authorize_spinto)
            .middleware(laravel::inertia::middleware(inertia::SpintoInertia))
            .group(handlers::routes);
    });
}
