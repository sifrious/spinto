use laravel::config::{Env, Section};

/// The payload policies `SPINTO_PAYLOADS` accepts.
pub const PAYLOAD_POLICIES: [&str; 2] = ["redacted", "hidden"];

/// The shortest `SPINTO_MCP_TOKEN` Spinto accepts without a warning.
pub const MCP_TOKEN_MIN_LENGTH: usize = 32;

/// Spinto's settings, read from the environment.
#[derive(Debug, Clone, Section)]
pub struct SpintoConfig {
    /// The path the dashboard is served at.
    #[env("SPINTO_PATH", default = "/spinto")]
    pub path: String,
    /// Turn the dashboard's routes off without removing the provider.
    #[env("SPINTO_ENABLED", default = true)]
    pub enabled: bool,
    /// `redacted` shows payloads with secret-looking keys and values hidden; `hidden` shows none.
    #[env("SPINTO_PAYLOADS", default = "redacted")]
    pub payloads: String,
    /// Extra JSON keys to redact, in addition to the built-in list.
    #[env("SPINTO_REDACT_KEYS", separator = ",")]
    pub redact_keys: Vec<String>,
    /// Payloads larger than this many bytes are cut.
    #[env("SPINTO_PAYLOAD_LIMIT", default = 65536)]
    pub payload_limit: usize,
    /// How often open pages re-read the store, in seconds.
    #[env("SPINTO_POLL_SECONDS", default = 5)]
    pub poll_seconds: u64,
    /// A bearer token for the HTTP MCP endpoint. Unset keeps the endpoint off.
    #[env("SPINTO_MCP_TOKEN")]
    pub mcp_token: Option<String>,
    /// This environment's page in Laravel Cloud, where Spinto links for what Cloud manages, such
    /// as the managed queues' failed jobs. Unset, Spinto links to Cloud's front page.
    #[env("SPINTO_CLOUD_URL")]
    pub cloud_url: Option<String>,
    /// Read, never set: the variable that gives the application's trace exporter an endpoint,
    /// as the runtime reads it, or `None` when no exporter is configured.
    #[env(with = trace_exporter)]
    pub trace_exporter: Option<String>,
    /// How many days of observations and worker check-ins `spinto:prune` keeps.
    #[env("SPINTO_RETENTION_DAYS", default = 7)]
    pub retention_days: u64,
    /// A trace viewer's page for one trace, with `{trace_id}` where the ID goes, such as
    /// `http://localhost:16686/trace/{trace_id}`. Unset, Spinto shows trace IDs without links.
    #[env("SPINTO_TRACE_URL")]
    pub trace_url: Option<String>,
}

/// The variable that configures the runtime's OTLP trace exporter. None when `OTEL_SDK_DISABLED`
/// is `true` or `OTEL_TRACES_EXPORTER` is `none`, which turn the exporter off.
fn trace_exporter(env: &Env) -> Option<String> {
    let set = |name: &str| {
        env.get::<String>(name)
            .filter(|value| !value.trim().is_empty())
    };
    let off = set("OTEL_SDK_DISABLED")
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
        || set("OTEL_TRACES_EXPORTER")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("none"));

    [
        "OTEL_EXPORTER_OTLP_TRACES_ENDPOINT",
        "OTEL_EXPORTER_OTLP_ENDPOINT",
    ]
    .into_iter()
    .find(|name| !off && set(name).is_some())
    .map(str::to_owned)
}

impl SpintoConfig {
    /// The settings that would make Spinto show more than its operator intended, or mount it
    /// somewhere it can't be served. Spinto refuses to boot with any of them.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();

        if !self.path.starts_with('/') {
            problems.push(format!(
                "SPINTO_PATH must start with `/`, such as `/spinto`, not `{}`",
                self.path
            ));
        }

        // Read the way the reader's `PayloadPolicy::from_config` reads it.
        let policy = self.payloads.trim();
        if !PAYLOAD_POLICIES
            .iter()
            .any(|known| policy.eq_ignore_ascii_case(known))
        {
            problems.push(format!(
                "SPINTO_PAYLOADS must be `redacted` or `hidden`, not `{}`: Spinto won't guess which payloads to show",
                self.payloads
            ));
        }

        if let Some(url) = &self.cloud_url
            && !url.starts_with("https://")
        {
            problems.push(format!(
                "SPINTO_CLOUD_URL must be an `https://` address, not `{url}`"
            ));
        }

        problems
    }

    /// Whether the MCP token is set but short enough to guess.
    #[must_use]
    pub fn mcp_token_is_weak(&self) -> bool {
        self.mcp_token
            .as_deref()
            .is_some_and(|token| !token.is_empty() && token.chars().count() < MCP_TOKEN_MIN_LENGTH)
    }
}
