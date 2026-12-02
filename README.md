# Spinto

A dashboard for [Laravel for Rust](https://laravel.com/rust/docs) durable workflows. Spinto shows every run, step, sleep, wait and retry exactly as the runtime recorded them, so you can see where a workflow is, what it already did, and what happened when a worker died halfway through.

> Spinto is an independent project. It is not part of Laravel or affiliated with Laravel Holdings.

**Status: in development.** Not released yet.

## What it reads

Spinto reads the workflow store's own tables (`workflow_runs`, `workflow_steps`, `workflow_waits`, `workflow_resumes`, `workflow_attributes`) and never writes to them. Values the runtime doesn't record are shown as unsupported rather than guessed.

## Repository layout

- `src/` — the `spinto` crate: service provider, contracts (`spinto.v1`), the store reader, the dashboard's routes and the MCP server.
- `resources/js/` — the React + Inertia + Flux frontend, prebuilt into `dist/` and embedded in the crate.
- `examples/onboarding/` — a Laravel for Rust application with a real customer-onboarding workflow to run Spinto against.
- `scripts/verify/` — local verification scripts, such as killing a real worker mid-step. See [`docs/verification/recovery.md`](docs/verification/recovery.md).
- `docs/` — [security](docs/security.md) and verification notes.

## Developing

```shell
npm ci && npm run build          # build the frontend into dist/
cargo build                      # build the crate and the example app
cd examples/onboarding && cargo run -- migrate
```

## License

MIT. See [LICENSE.md](LICENSE.md).
