//! Page handlers. Each page's handler lives in its own module.

mod environment;
mod exports;
mod failures;
mod list;
mod observed;
mod overview;
mod queues;
mod run;
mod runs;
mod verification;
mod waiting;
mod workflows;

use laravel::routing::Router;

use crate::config::SpintoConfig;
use crate::contracts::CONTRACT_VERSION;
use crate::contracts::admin::{NavigationItem, Panel};

pub fn routes(route: &mut Router) {
    route.get("/", overview::show);
    route.get("/runs", runs::index);
    route.get("/runs/{run}", run::show);
    route.get("/failures", failures::index);
    route.get("/waiting", waiting::index);
    route.get("/workflows", workflows::index);
    route.get("/queues", queues::index);
    route.get("/failed-jobs", queues::failed_jobs);
    route.get("/failed-jobs/{job}", queues::failed_job);
    route.get("/batches", queues::batches);
    route.get("/batches/{batch}", queues::batch);
    route.get("/workers", observed::workers);
    route.get("/traces", observed::traces);
    route.get("/jobs/{job}", observed::job);
    route.get("/verification", verification::index);
    route.get("/environment", environment::show);
    route.get("/reports/run/{run}", exports::run);
    route.get("/reports/{report}", exports::report);
}

/// One page of the panel, as the navigation lists it.
struct Section {
    key: &'static str,
    label: &'static str,
    /// The page's path under the panel's.
    href: &'static str,
    /// A Heroicons name the frontend bundles (`resources/js/layouts/navigationIcons.ts`).
    icon: &'static str,
    group: Option<&'static str>,
    /// Whether the page exists. A section whose records Spinto doesn't read yet stays out of the
    /// navigation until its page and its route do: the panel never links to a placeholder.
    ready: bool,
}

const fn section(
    key: &'static str,
    label: &'static str,
    href: &'static str,
    icon: &'static str,
    group: Option<&'static str>,
    ready: bool,
) -> Section {
    Section {
        key,
        label,
        href,
        icon,
        group,
        ready,
    }
}

const WORKFLOWS: Option<&str> = Some("Workflows");
const QUEUES: Option<&str> = Some("Queues");

/// The panel's sections in the order the navigation lists them. Items of one group stay adjacent.
#[rustfmt::skip]
const SECTIONS: [Section; 12] = [
    section("overview", "Overview", "", "squares-2x2", None, true),
    section("runs", "Runs", "/runs", "queue-list", WORKFLOWS, true),
    section("failures", "Failures", "/failures", "exclamation-triangle", WORKFLOWS, true),
    section("waiting", "Waiting", "/waiting", "pause-circle", WORKFLOWS, true),
    section("workflows", "Definitions", "/workflows", "rectangle-stack", WORKFLOWS, true),
    section("verification", "Verification", "/verification", "check-badge", WORKFLOWS, true),
    section("queues", "Queues", "/queues", "inbox-stack", QUEUES, true),
    section("failed-jobs", "Failed jobs", "/failed-jobs", "exclamation-circle", QUEUES, true),
    section("batches", "Batches", "/batches", "rectangle-group", QUEUES, true),
    section("workers", "Workers", "/workers", "cpu-chip", QUEUES, true),
    section("traces", "Traces", "/traces", "bars-3-bottom-left", QUEUES, true),
    section("environment", "Environment", "/environment", "server-stack", None, true),
];

/// The panel every page receives as the `spinto` shared prop.
pub fn shared(settings: &SpintoConfig) -> Panel {
    let base = settings.path.trim_end_matches('/');

    Panel {
        id: "spinto".into(),
        brand: "Spinto".into(),
        path: base.into(),
        navigation: navigation(base, &SECTIONS),
        contract_version: CONTRACT_VERSION.into(),
        read_only: true,
        payloads: crate::workflows::PayloadPolicy::from_config(settings).describe(),
    }
}

fn navigation(base: &str, sections: &[Section]) -> Vec<NavigationItem> {
    sections
        .iter()
        .filter(|section| section.ready)
        .map(|section| NavigationItem {
            key: section.key.into(),
            label: section.label.into(),
            href: format!("{base}{}", section.href),
            icon: section.icon.into(),
            badge: None,
            group: section.group.map(Into::into),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(items: &[NavigationItem]) -> Vec<&str> {
        items.iter().map(|item| item.key.as_str()).collect()
    }

    #[test]
    fn the_navigation_lists_only_pages_that_exist() {
        let items = navigation("/spinto", &SECTIONS);

        assert_eq!(
            keys(&items),
            [
                "overview",
                "runs",
                "failures",
                "waiting",
                "workflows",
                "verification",
                "queues",
                "failed-jobs",
                "batches",
                "workers",
                "traces",
                "environment"
            ]
        );
        assert_eq!(items[0].href, "/spinto");
        assert_eq!(items[4].label, "Definitions");
        assert_eq!(items[4].group.as_deref(), Some("Workflows"));
        assert_eq!(items[5].href, "/spinto/verification");
        assert_eq!(items[5].group.as_deref(), Some("Workflows"));
        assert_eq!(items[7].href, "/spinto/failed-jobs");
        assert_eq!(items[7].group.as_deref(), Some("Queues"));
        assert_eq!(items[9].href, "/spinto/workers");
        assert_eq!(items[10].href, "/spinto/traces");
        assert_eq!(items[10].group.as_deref(), Some("Queues"));
        assert_eq!(items[11].href, "/spinto/environment");
        assert_eq!(items[11].group, None);
    }

    #[test]
    fn a_ready_section_joins_its_group() {
        let sections = [
            section("overview", "Overview", "", "squares-2x2", None, true),
            section("queues", "Queues", "/queues", "inbox-stack", QUEUES, true),
            section(
                "batches",
                "Batches",
                "/batches",
                "rectangle-group",
                QUEUES,
                false,
            ),
        ];
        let items = navigation("", &sections);

        assert_eq!(keys(&items), ["overview", "queues"]);
        assert_eq!(items[1].href, "/queues");
        assert_eq!(items[1].group.as_deref(), Some("Queues"));
    }

    #[test]
    fn each_group_is_listed_in_one_place() {
        let mut seen: Vec<&str> = Vec::new();
        let mut previous = None;

        for section in &SECTIONS {
            if let Some(group) = section.group
                && previous != Some(group)
            {
                assert!(!seen.contains(&group), "{group} is split in two");
                seen.push(group);
            }
            previous = section.group;
        }
    }
}
