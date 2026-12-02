use laravel::config::Section;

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
}
