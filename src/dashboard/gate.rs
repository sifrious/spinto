use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::container::Inject;
use laravel::http::{Next, Request, Response, middleware};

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
#[middleware]
pub async fn authorize_spinto(
    gate: Inject<SpintoGate>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    if !gate.allows(&request).await? {
        laravel::abort!(403);
    }

    Ok(next.run(request).await)
}
