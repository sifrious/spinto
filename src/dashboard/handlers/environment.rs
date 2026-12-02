use laravel::inertia::{self, Page, props};

use super::list::Outcome;
use crate::workflows::Reader;

/// What this deployment lets Spinto read, and why it can't read the rest. Read once per visit:
/// the configuration behind it changes only when the application restarts.
pub async fn show() -> Page {
    let capabilities = Outcome::of("capabilities", Reader::new().capabilities().await);

    inertia::render(
        "Environment",
        props! {
            capabilities => capabilities,
        },
    )
}
