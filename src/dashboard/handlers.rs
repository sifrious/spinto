use laravel::routing::Router;
use laravel::inertia::{self, Page, props};

use crate::config::SpintoConfig;
use crate::contracts::admin::{NavigationItem, Panel};
use crate::contracts::CONTRACT_VERSION;

pub fn routes(route: &mut Router) {
    route.get("/", overview);
}

/// The panel every page receives as the `spinto` shared prop.
pub fn shared(settings: &SpintoConfig) -> Panel {
    let base = settings.path.trim_end_matches('/');
    let item = |key: &str, label: &str, href: &str, icon: &str| NavigationItem {
        key: key.into(),
        label: label.into(),
        href: format!("{base}{href}"),
        icon: icon.into(),
        badge: None,
    };

    Panel {
        id: "spinto".into(),
        brand: "Spinto".into(),
        path: base.into(),
        navigation: vec![
            item("overview", "Overview", "", "squares-2x2"),
            item("runs", "Runs", "/runs", "queue-list"),
            item("failures", "Failures", "/failures", "exclamation-triangle"),
            item("waiting", "Waiting", "/waiting", "pause-circle"),
            item("workflows", "Workflows", "/workflows", "rectangle-stack"),
        ],
        contract_version: CONTRACT_VERSION.into(),
        read_only: true,
    }
}

pub async fn overview() -> Page {
    inertia::render("Overview", props! { ready => true })
}
