---
layout: docs
title: "Quickstart"
nav_title: "Quickstart"
permalink: /docs/quickstart/
source: docs/quickstart.md
source_commit: 3ec26b39996f7626939e55d23ca174ecf2b6e635
---
{% raw %}
Spinto is a dashboard for [Laravel for Rust](https://laravel.com/rust/docs) durable workflows and queues. In about five minutes you'll have it open on a real run.

## Requirements

- Node.js 22, to build Spinto's frontend once.
- PostgreSQL, for the example application.
- For your own application: [Laravel for Rust](https://laravel.com/rust/docs) 0.1.4 or later, with the `database` workflow store.

## Get a copy

Clone the repository to run the example, and build the frontend once. The crate embeds the built `dist/` folder when it compiles:

```shell
git clone https://github.com/sifrious/spinto.git
cd spinto
npm ci && npm run build
```

## Run the example

The repository includes `examples/onboarding`, a Laravel for Rust application with a customer-onboarding workflow that retries, sleeps, waits for an approval and builds a welcome pack. With PostgreSQL running:

```shell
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

The run then fails to provision twice, retries, builds the welcome pack for 20 seconds, sleeps through a 10-second cooling-off period and completes.

## Add Spinto to your application

Spinto 0.1.0 is on [crates.io](https://crates.io/crates/spinto). Add it to your application:

```shell
cargo add spinto
```

The published crate already includes the built frontend.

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

Spinto's pages are now at `/spinto`, for the people `SpintoAccess` lets in. Spinto refuses every request until you tell it who may look. The [Installation](../installation/) guide covers authorizing access, configuration, and the rest.

The example above already mounts Spinto this way. Use these steps when you want the dashboard on your own application.

## Next steps

- [Installation](../installation/) covers requirements, authorization, configuration, and the example in more detail.
- [Deployment](../deployment/) shows how to run Spinto next to your own queue workers or on Laravel Cloud.
- [The reader](../reader/) explains how Spinto turns the workflow store's rows into runs, timelines, graphs and redacted payloads.

{% endraw %}
