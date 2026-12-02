# Spinto

A dashboard for [Laravel for Rust](https://laravel.com/rust/docs) durable workflows and queues. Spinto shows every run, step, sleep, wait and retry exactly as the runtime recorded them, the queues and batches around them, and what happened when a worker died halfway through.

> Spinto is an independent project. It is not part of Laravel or affiliated with Laravel Holdings.

**Status: in development.** Not released yet.

## What it shows

- **Workflow runs**: each run's steps, sleeps and waits in the order the runtime reached them, what a waiting run waits for and when it wakes, and each step's tries, output and last error, redacted.
- **Queues**: each queue's depth, failed jobs with their redacted payloads, and batches with their jobs.
- **Expected behaviors**: checks your application declares, such as "the welcome pack builds within 10 seconds", shown beside each run's status and never changing it.
- **Your deployment's capabilities**: what this store, these queue drivers and this platform can report, and why anything they can't is missing.
- **An MCP server**, so an agent can ask the same questions and get the same redacted records.

## What it reads

Spinto reads the tables your application already writes: the workflow store's (`workflow_runs`, `workflow_steps`, `workflow_waits`, `workflow_resumes`, `workflow_attributes`), `failed_jobs`, `job_batches` and `job_batch_jobs`. It never writes to them, and it never guesses: a value the runtime doesn't record is shown as unsupported, not as zero.

On Laravel Cloud, Spinto links to Cloud for what Cloud keeps, such as the managed queues' failed jobs, logs and scaling. See [Deployment](docs/deployment.md).

## Documentation

- [Installation](docs/installation.md)
- [Deployment](docs/deployment.md): self-hosted workers and Laravel Cloud
- [Queues](docs/queues.md)
- [Expected behaviors](docs/checks.md)
- [MCP server](docs/mcp.md)
- [Security](docs/security.md)
- [How Spinto reads the workflow store](docs/architecture/reader.md) and [compatibility](docs/compatibility/laravel-rust.md)
- [Verifying worker interruption and recovery](docs/verification/recovery.md)

`SPEC.md` lists what Spinto must do, and `STATE.md` lists what it reads, derives and stores.

## Repository layout

- `src/`: the `spinto` crate, with its service provider, contracts (`spinto.v1`), the workflow and queue readers, expected behaviors, the dashboard's routes and the MCP server.
- `resources/js/`: the React, Inertia and Flux frontend, built into `dist/` and embedded in the crate.
- `examples/onboarding/`: a Laravel for Rust application with a real customer-onboarding workflow and a batch import to run Spinto against.
- `scripts/verify/`: local verification scripts, such as killing a real worker mid-step.

## Developing

```shell
npm ci && npm run build          # build the frontend into dist/
cargo build                      # build the crate and the example application
cargo test --workspace
npx vitest run
```

[Installation](docs/installation.md#example-application) walks through running the example application.

## License

MIT. See [LICENSE.md](LICENSE.md).
