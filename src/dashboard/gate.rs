use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::auth::Authenticate;
use laravel::container::Inject;
use laravel::http::{Next, Request, Response, StatusCode, middleware};

use crate::provider::Authorize;

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The host's [`Authorize`], with its future boxed so it can live behind `dyn`.
pub trait Gate: Send + Sync + 'static {
    fn allows<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<bool>>;
}

pub struct AuthorizeGate<A>(pub A);

impl<A: Authorize> Gate for AuthorizeGate<A> {
    fn allows<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(self.0.authorize(request))
    }
}

/// The gate the host registered, or `None` when it registered none and every request is refused.
#[derive(Clone)]
pub struct SpintoGate(pub Option<Arc<dyn Gate>>);

impl SpintoGate {
    pub async fn allows(&self, request: &Request) -> laravel::Result<bool> {
        match &self.0 {
            Some(gate) => gate.allows(request).await,
            None => Ok(false),
        }
    }
}

/// Refuses every request the host's gate doesn't allow, before any workflow data is read.
///
/// A guest's browser is sent to log in, the way `Authenticate` sends it: to the host's login page,
/// remembering the page for `Redirect::intended`, or a `401` when the host has no login page.
/// Everyone else, including every request that expects JSON, gets a `403`. A host without a
/// session guard can't tell guests apart, so its refusals are all `403`s. No refusal carries
/// anything from the workflow store.
#[middleware]
pub async fn authorize_spinto(
    gate: Inject<SpintoGate>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    if gate.allows(&request).await? {
        return Ok(next.run(request).await);
    }

    if request.expects_json() || !matches!(request.authenticated().await, Ok(false)) {
        laravel::abort!(403);
    }

    // `Authenticate` refuses a guest with the framework's own response. It passes a request on
    // only for a signed-in user, which this request isn't; if it ever did, the page is dropped.
    // Without a session guard it fails instead, and the refusal stays a `403`.
    match Authenticate.handle(request, next).await {
        Err(refused) if refused.status() == StatusCode::UNAUTHORIZED => Err(refused),
        _ => laravel::abort!(403),
    }
}
