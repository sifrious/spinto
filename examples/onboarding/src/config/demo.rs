use laravel::config::Section;

/// The demo's own settings.
#[derive(Debug, Clone, Section)]
pub struct Demo {
    /// Opens Spinto to everyone, signed in or not, but only while `APP_ENV` is `local`. For taking
    /// screenshots without logging in; never set it anywhere else.
    #[env("SPINTO_DEMO_OPEN", default = false)]
    pub open_spinto: bool,
    /// The password the seeder gives `ops@spinto.test`. Unset, the seeder makes one up and prints it.
    #[env("SPINTO_DEMO_PASSWORD")]
    pub password: Option<String>,
}
