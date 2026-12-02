use laravel::inertia::{self, Page};
use laravel::routing::Params;

pub async fn show(Params(run): Params<String>) -> Page {
    let _ = run;
    inertia::render("Runs/Show", ())
}
