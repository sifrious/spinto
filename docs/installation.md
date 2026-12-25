# Installation

- [Requirements](#requirements)
- [Adding Spinto to an application](#adding-spinto)
- [Letting people in](#letting-people-in)
- [Configuration](#configuration)
- [Upgrading](#upgrading)
- [Rolling back](#rolling-back)
- [Trying it with the example application](#example-application)

<a name="requirements"></a>
## Requirements

- Rust 1.99 or later, for the 2024 edition. A clone of Spinto pins 1.100.1 in `rust-toolchain.toml`, which rustup installs the first time you build in the clone.
- A [Laravel for Rust](https://laravel.com/rust/docs) application on `laravel-rust` 0.4. The [compatibility table](compatibility/laravel-rust.md#supported-versions) says what was checked against what. An application on `laravel-rust` 0.1 uses Spinto 0.1.
- A C compiler, which Rust already needs. `laravel-rust` 0.4 brings in `aws-lc-sys` for TLS, and its build can also use CMake when CMake is installed.
- The `database` workflow store. Spinto lists runs by reading its tables; with the `memory` store it can still open one run by its ID.
- Node.js 22 only if you build Spinto from a clone. The published crate already includes the frontend.

<a name="adding-spinto"></a>
## Adding Spinto to an application

Spinto 0.2.0, the version for `laravel-rust` 0.4, isn't on [crates.io](https://crates.io/crates/spinto) yet. Until it is, clone Spinto beside your application and build its frontend once:

```shell
git clone https://github.com/sifrious/spinto.git ../spinto
cd ../spinto
npm ci && npm run build
```

Then depend on the clone in your application's `Cargo.toml`:

```toml
[dependencies]
spinto = { path = "../spinto" }
```

An application on `laravel-rust` 0.1 uses the published 0.1.0, which already includes the built frontend:

```shell
cargo add spinto@0.1
```

And register the provider in your application's builder:

```rust
// src/app.rs
use crate::http::spinto_access::SpintoAccess;

Application::configure()
    .with_providers(|providers| {
        providers.add(spinto::Spinto::new().authorize(SpintoAccess));
    })
```

Then run your application's migrations. Spinto registers two tables of its own, for the job attempts and worker check-ins it records (see [Observations](observations.md)):

```shell
cargo run -- migrate
```

Spinto's pages are now at `/spinto`, for the people `SpintoAccess` lets in.

<a name="letting-people-in"></a>
## Letting people in

Spinto refuses every request until you tell it who may look. Implement `spinto::Authorize`; it gets the request and answers yes or no:

```rust
// src/http/spinto_access.rs
use laravel::http::Request;

use crate::models::User;

pub struct SpintoAccess;

impl spinto::Authorize for SpintoAccess {
    async fn authorize(&self, request: &Request) -> laravel::Result<bool> {
        let user: Option<User> = request.user().await?;

        Ok(user.is_some_and(|user| user.email.ends_with("@example.com")))
    }
}
```

A guest is sent to your login page, if you marked one, and everyone else gets a `403`. The [security guide](security.md) covers what Spinto redacts and how its pages are protected.

To show a check's result beside each run, such as "the welcome pack builds within 10 seconds", declare expected behaviors with `.expect(..)`. See [Expected behaviors](checks.md).

<a name="configuration"></a>
## Configuration

Spinto reads its settings from the environment:

| Variable | Default | What it does |
| --- | --- | --- |
| `SPINTO_PATH` | `/spinto` | Where the pages are served |
| `SPINTO_ENABLED` | `true` | Turns the pages off without removing the provider |
| `SPINTO_PAYLOADS` | `redacted` | `redacted` shows payloads with secrets hidden; `hidden` shows none |
| `SPINTO_REDACT_KEYS` | none | More JSON keys to redact, comma-separated |
| `SPINTO_PAYLOAD_LIMIT` | `65536` | Payloads larger than this many bytes are cut |
| `SPINTO_POLL_SECONDS` | `5` | How often open pages re-read the store |
| `SPINTO_MCP_TOKEN` | none | Turns on the HTTP [MCP endpoint](mcp.md) for agents holding this token |
| `SPINTO_CLOUD_URL` | none | Your environment's page in Laravel Cloud, for [links to Cloud](deployment.md#cloud-url) |
| `SPINTO_TRACE_URL` | none | Your trace viewer's page for one trace, with `{trace_id}` where the ID goes, for [trace links](observations.md#traces) |
| `SPINTO_RETENTION_DAYS` | `7` | How many days of job attempts and worker check-ins Spinto keeps |

Spinto refuses to boot with a setting it can't follow, such as an unknown payload policy, a path without a leading `/`, or a Cloud URL that isn't `https`, and says which one. It warns when the MCP token is short enough to guess.

<a name="upgrading"></a>
## Upgrading

Read the new version's section of [CHANGELOG.md](../CHANGELOG.md). Spinto 0.2.0 needs `laravel-rust` 0.4, and Spinto 0.1.0 needs 0.1, so going from one to the other moves your application to the other line too. Change your application's `laravel-rust` requirement and its code as Laravel for Rust asks, and if you added 0.1.0 from crates.io, depend on a clone instead.

Then put the clone at the new version, build its frontend, build your application and run its migrations. 0.2.0 isn't tagged yet, so it's the `main` branch:

```shell
cd ../spinto
git fetch origin && git checkout origin/main
npm ci && npm run build
cd ../your-app
cargo build
cargo run -- migrate
```

Deploy the way you always do: run the migrations, then start the new servers and workers. The worker records Spinto's observations, so restart your workers too, with `queue:restart` if something supervises them. A worker that's still running the earlier version keeps recording what that version records, and its runs show up like the others.

Spinto's migrations change its own two tables at most. They never touch a run, a job or a batch.

<a name="rolling-back"></a>
## Rolling back

Put the clone back at the earlier version and build, then restart the servers and workers. Going back to 0.1.0 also means putting your application back on `laravel-rust` 0.1, in its `Cargo.toml` and in its code:

```shell
cd ../spinto
git checkout v0.1.0
npm ci && npm run build
cd ../your-app
cargo build
```

Leave the database as it is. Laravel for Rust's migrations only go forward, and the earlier version ignores a column or a table it doesn't know. Every record it wrote and every record the newer version wrote stays readable. A release that can't be rolled back this way says so in its changelog.

[`scripts/verify/fresh-host.sh`](verification/release.md#new-application) checks this before a release: it installs the last release in an application, runs a workflow and a batch, upgrades, runs them again, rolls back and runs them once more, all on one database, and checks those records on each side. Across the 0.1 and 0.4 lines it does so only with `APPLICATION=minimal`, a small application it can rewrite for each line. It says nothing about your application's own code and tables.

<a name="example-application"></a>
## Trying it with the example application

The [Quickstart](quickstart.md#run-the-example) runs `examples/onboarding`, a Laravel for Rust application with a customer-onboarding workflow that retries, sleeps, waits for an approval and builds a welcome pack. `demo:approve 1 --reject` rejects the customer instead of approving it.

To fill a database of its own with every state Spinto shows (a run in each status, a batch import with a failing part, and a run whose worker is killed mid-step), run one script from the repository root. It takes everything but `DATABASE_URL` from the example's `.env`, `APP_KEY` included. It migrates and seeds the database, leaves the evidence in the directory you name, and serves the dashboard until you press Ctrl-C:

```shell
createdb spinto_demo
# Name your PostgreSQL role: laravel-rust 0.4 connects as `postgres` when the URL names none.
DATABASE_URL=postgres://$USER@127.0.0.1/spinto_demo scripts/demo/launch.sh ~/spinto-demo
```
