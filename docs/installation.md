---
layout: docs
title: "Installation"
nav_title: "Installation"
permalink: /docs/installation/
source: docs/installation.md
source_commit: 3ec26b39996f7626939e55d23ca174ecf2b6e635
---
{% raw %}

- [Requirements](#requirements)
- [Adding Spinto to an application](#adding-spinto)
- [Letting people in](#letting-people-in)
- [Configuration](#configuration)
- [Trying it with the example application](#example-application)

<a name="requirements"></a>
## Requirements

- A [Laravel for Rust](https://laravel.com/rust/docs) application on `laravel-rust` 0.1.4 or later.
- The `database` workflow store. Spinto lists runs by reading its tables; with the `memory` store it can still open one run by its ID.
- Node.js 22 only if you build Spinto from a clone. The published crate already includes the frontend.

<a name="adding-spinto"></a>
## Adding Spinto to an application

Spinto 0.1.0 is on [crates.io](https://crates.io/crates/spinto). Add it to your application:

```shell
cargo add spinto
```

The published crate already includes the built frontend. If you're working on Spinto itself, you can still depend on a local clone: build the frontend with `npm ci && npm run build`, then set `spinto = { path = "../spinto" }`.

And register the provider in your application's builder:

```rust
// src/app.rs
use crate::http::spinto_access::SpintoAccess;

Application::configure()
    .with_providers(|providers| {
        providers.add(spinto::Spinto::new().authorize(SpintoAccess));
    })
```

Then run your application's migrations. Spinto registers two tables of its own, for the job attempts and worker check-ins it records (see [Observations](../observations/)):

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

A guest is sent to your login page, if you marked one, and everyone else gets a `403`. The [security guide](../security/) covers what Spinto redacts and how its pages are protected.

To show a check's result beside each run, such as "the welcome pack builds within 10 seconds", declare expected behaviors with `.expect(..)`. See [Expected behaviors](../checks/).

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
| `SPINTO_MCP_TOKEN` | none | Turns on the HTTP [MCP endpoint](../mcp/) for agents holding this token |
| `SPINTO_CLOUD_URL` | none | Your environment's page in Laravel Cloud, for [links to Cloud](../deployment/#cloud-url) |
| `SPINTO_TRACE_URL` | none | Your trace viewer's page for one trace, with `{trace_id}` where the ID goes, for [trace links](../observations/#traces) |
| `SPINTO_RETENTION_DAYS` | `7` | How many days of job attempts and worker check-ins Spinto keeps |

Spinto refuses to boot with a setting it can't follow, such as an unknown payload policy, a path without a leading `/`, or a Cloud URL that isn't `https`, and says which one. It warns when the MCP token is short enough to guess.

<a name="example-application"></a>
## Trying it with the example application

The repository includes `examples/onboarding`, a Laravel for Rust application with a customer-onboarding workflow that retries, sleeps, waits for an approval and builds a welcome pack. With PostgreSQL running:

```shell
npm ci && npm run build
cargo build
cd examples/onboarding
cp .env.example .env                      # then set DATABASE_URL
../../target/debug/onboarding key:generate # sets APP_KEY, which sessions need
../../target/debug/onboarding migrate
../../target/debug/onboarding db:seed      # prints the demo operator's password
../../target/debug/onboarding queue:work &
../../target/debug/onboarding demo:start --failures 2 --pack-seconds 20
../../target/debug/onboarding serve
```

Open `http://127.0.0.1:8000/spinto` and sign in as `ops@spinto.test` with the password `db:seed` printed.

The run stops at once to wait for an approval. Approve customer 1, the customer `demo:start` printed, from another terminal in `examples/onboarding`:

```shell
../../target/debug/onboarding demo:approve 1
```

The run then fails to provision twice, retries, builds the welcome pack for 20 seconds, sleeps through a 10-second cooling-off period and completes. `demo:approve 1 --reject` rejects the customer instead.

To fill a database of its own with every state Spinto shows (a run in each status, a batch import with a failing part, and a run whose worker is killed mid-step), run one script from the repository root. It takes everything but `DATABASE_URL` from the example's `.env` above, `APP_KEY` included. It migrates and seeds the database, leaves the evidence in the directory you name, and serves the dashboard until you press Ctrl-C:

```shell
DATABASE_URL=postgres://127.0.0.1/spinto_demo scripts/demo/launch.sh ~/spinto-demo
```

{% endraw %}
