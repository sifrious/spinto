# Quickstart

Spinto is a dashboard for [Laravel for Rust](https://laravel.com/rust/docs) durable workflows and queues. In about five minutes you'll have it open on a real run.

## Requirements

- Rust with rustup. The repository pins 1.100.1 in `rust-toolchain.toml`, which rustup installs on your first build there. An application of your own needs 1.99 or later.
- Node.js 22, to build Spinto's frontend once.
- PostgreSQL, for the example application, running on this machine with a role that can create databases.
- For your own application: [Laravel for Rust](https://laravel.com/rust/docs) 0.4, with the `database` workflow store. An application on 0.1 uses Spinto 0.1.

## Get a copy

Clone the repository to run the example, and build the frontend once. The crate embeds the built `dist/` folder when it compiles:

```shell
git clone https://github.com/sifrious/spinto.git
cd spinto
npm ci && npm run build
```

## Run the example

The repository includes `examples/onboarding`, a Laravel for Rust application with a customer-onboarding workflow that retries, sleeps, waits for an approval and builds a welcome pack. Give it a database of its own:

```shell
createdb spinto_quickstart
```

The example's `.env.example` points at that database but names no role, and `laravel-rust` 0.4 connects as `postgres` when the URL has none. In the `.env` you're about to make, name your role: `DATABASE_URL=postgres://role@127.0.0.1/spinto_quickstart`, or `postgres://role:password@127.0.0.1/spinto_quickstart` with a password. Homebrew and Postgres.app create a role named after your user, which `whoami` prints. If `createdb` says your role doesn't exist, `sudo -u postgres createuser --createdb --pwprompt "$USER"` creates it on most Linux distributions.

Then build the example and start a run:

```shell
cargo build
cd examples/onboarding
cp .env.example .env
# Now name your role in DATABASE_URL, in .env.
../../target/debug/onboarding key:generate # sets APP_KEY, which sessions need
../../target/debug/onboarding migrate
../../target/debug/onboarding db:seed      # prints the demo operator's password
../../target/debug/onboarding queue:work &
../../target/debug/onboarding demo:start --failures 2 --pack-seconds 20
../../target/debug/onboarding serve
```

Open `http://127.0.0.1:8000/spinto` and sign in as `ops@spinto.test` with the password `db:seed` printed. If something else already uses port 8000, serve on another one and say so in `APP_URL`, which the example's links are made from:

```shell
APP_URL=http://127.0.0.1:8080 ../../target/debug/onboarding serve --port 8080
```

The run stops at once to wait for an approval. Approve customer 1, the customer `demo:start` printed, from another terminal in `examples/onboarding`:

```shell
../../target/debug/onboarding demo:approve 1
```

The run then fails to provision twice, retries, builds the welcome pack for 20 seconds, sleeps through a 10-second cooling-off period and completes.

When you're done, press Ctrl-C to stop the server. The worker is still running in the background of that terminal. Stop it, and drop the database:

```shell
kill %1
dropdb spinto_quickstart
```

## Add Spinto to your application

Spinto 0.2.0, the version for `laravel-rust` 0.4, isn't on [crates.io](https://crates.io/crates/spinto) yet. Until it is, depend on the clone you made above, in your application's `Cargo.toml`. With the clone beside your application:

```toml
[dependencies]
spinto = { path = "../spinto" }
```

An application on `laravel-rust` 0.1 runs `cargo add spinto@0.1` instead.

Register the provider in your application's builder:

```rust
// src/app.rs
use crate::http::spinto_access::SpintoAccess;

Application::configure()
    .with_providers(|providers| {
        providers.add(spinto::Spinto::new().authorize(SpintoAccess));
    })
```

Then run your application's migrations. Spinto registers two tables of its own, for the job attempts and worker check-ins it records:

```shell
cargo run -- migrate
```

Spinto's pages are now at `/spinto`, for the people `SpintoAccess` lets in. Spinto refuses every request until you tell it who may look. The [Installation](installation.md) guide covers authorizing access, configuration, and the rest.

The example above already mounts Spinto this way. Use these steps when you want the dashboard on your own application.

## Next steps

- [Installation](installation.md) covers requirements, authorization, configuration, and the example in more detail.
- [Deployment](deployment.md) shows how to run Spinto next to your own queue workers or on Laravel Cloud.
- [The reader](architecture/reader.md) explains how Spinto turns the workflow store's rows into runs, timelines, graphs and redacted payloads.
