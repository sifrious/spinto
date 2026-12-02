# Spinto

Spinto is a read-only dashboard for [Laravel for Rust](https://laravel.com/rust/docs) durable workflows and queues. Open a run and you see every step, sleep, wait and retry exactly as the runtime recorded them, the queues and batches around it, and what happened when a worker died halfway through.

> Spinto is an independent project. It is not part of Laravel or affiliated with Laravel Holdings.

**Version 0.1.0** is on [crates.io](https://crates.io/crates/spinto).

```shell
cargo add spinto
```

The [Quickstart](docs/quickstart.md) takes you from there to a dashboard showing a real run.

## What you see

- **Workflow runs**: each run's steps, sleeps and waits in the order the runtime reached them, what a waiting run waits for and when it wakes, and each step's tries, output and last error, redacted.
- **Queues**: each queue's depth, failed jobs with their redacted payloads, and batches with their jobs.
- **Workers and job history**: which `queue:work` processes are checking in, every job attempt Spinto observed, and each run's attempt tree (job attempt, advance, step try), linked to your trace viewer.
- **Expected behaviors**: checks your application declares, such as "the welcome pack builds within 10 seconds", shown beside each run's status and never changing it, and across each workflow's recent runs.
- **Your deployment's capabilities**: what this store, these queue drivers and this platform can report, and why anything they can't is missing.
- **An MCP server**, so your agent can ask the same questions and get the same redacted records.

## What Spinto reads

Spinto reads the tables your application already writes: the workflow store's (`workflow_runs`, `workflow_steps`, `workflow_waits`, `workflow_resumes`, `workflow_attributes`), `failed_jobs`, `job_batches` and `job_batch_jobs`. It never writes to them, and it never guesses. A value the runtime doesn't record is shown as unsupported, not as zero.

The runtime forgets earlier tries and keeps no job history or list of workers, so Spinto records those itself, in two tables of its own, through the runtime's public events and spans. [Observations](docs/observations.md) has the details.

On Laravel Cloud, Spinto links to Cloud for what Cloud keeps, such as the managed queues' failed jobs, logs and scaling. [Deployment](docs/deployment.md) explains how.

## Documentation

- [Quickstart](docs/quickstart.md)
- [Installation](docs/installation.md)
- [Deployment](docs/deployment.md): self-hosted workers and Laravel Cloud
- [Queues](docs/queues.md)
- [Observations](docs/observations.md): job history, workers and traces
- [Expected behaviors](docs/checks.md)
- [MCP server](docs/mcp.md)
- [Security](docs/security.md)
- [How Spinto reads the workflow store](docs/architecture/reader.md) and [compatibility](docs/compatibility/laravel-rust.md)
- [Verifying worker interruption and recovery](docs/verification/recovery.md)

`SPEC.md` lists what Spinto must do, and `STATE.md` lists what it reads, derives and stores.

## Repository layout

- `src/`: the `spinto` crate, with its service provider, contracts (`spinto.v1`), the workflow and queue readers, the observer, expected behaviors, the dashboard's routes and the MCP server.
- `database/migrations/`: the observer's two tables.
- `resources/js/`: the React, Inertia and Tailwind frontend, with its own components in `resources/js/kit/` on Base UI, built into `dist/` and embedded in the crate.
- `examples/onboarding/`: a Laravel for Rust application with a real customer-onboarding workflow and a batch import to run Spinto against.
- `scripts/demo/launch.sh`: fills a database with every state Spinto shows and serves the dashboard.
- `scripts/verify/`: local verification scripts, such as killing a real worker mid-step.

## Developing

```shell
npm ci && npm run build          # build the frontend into dist/
cargo build                      # build the crate and the example application
cargo test --workspace
npx vitest run
```

`cargo test --workspace` needs no database: without a `DATABASE_URL` in the environment or in `examples/onboarding/.env`, the example's tests use an in-memory SQLite database. The tests marked `#[ignore]` need the example's `.env` pointing at Postgres; run them with `cargo test --test <name> -- --ignored`.

[Installation](docs/installation.md#example-application) walks through running the example application.

## License

MIT. See [LICENSE.md](LICENSE.md).
