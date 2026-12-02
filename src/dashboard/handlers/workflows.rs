use laravel::inertia::{self, Page};

pub async fn index() -> Page {
    inertia::render("Workflows/Index", ())
}
