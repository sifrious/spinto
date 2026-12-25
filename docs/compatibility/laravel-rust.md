# Laravel for Rust Compatibility

- [Supported Versions](#supported-versions)
- [What Was Run](#what-was-run)
- [The Columns Spinto Reads](#the-columns-spinto-reads)
- [Runtime Behavior Spinto Relies On](#runtime-behavior-spinto-relies-on)
- [What the Runtime Doesn't Record](#what-the-runtime-doesnt-record)
- [Known Runtime Issues](#known-runtime-issues)
- [Checking a New Version](#checking-a-new-version)

<a name="supported-versions"></a>
## Supported Versions

| Spinto | `laravel-rust` | Checked against |
| --- | --- | --- |
| 0.1.0 | 0.1.4 | crates.io `laravel-rust 0.1.4`, and the `laravel/rust-framework` source at commit `3693a2d` |
| 0.2.0 | 0.4.0 | crates.io `laravel-rust 0.4.0` |

The `workflow` crate and the `workflow::tables!` migration published as 0.1.4 are identical to the source at `3693a2d`.

Spinto 0.2.0 needs `laravel-rust` 0.4, and Spinto 0.1 stays on the 0.1 line. From 0.1.4 to 0.4.0 the workflow and queue tables kept every column Spinto reads; only the `jobs` index changed, from `queue` to `(queue, id)`. What changed for Spinto's own code was the API: `laravel::db::migrations!` is declared at module level, `db::AnyConnection` and `db::AnyTransaction` are now `db::Connection` and `db::Transaction`, and `Batch`'s constructor is kept for the framework, so the batch agreement check compares a copy of what `find_batch` returns.

Spinto has no public API to list runs to build on, so it reads the `database` workflow store's tables. A change to those tables, or to what the runtime writes in them, can break Spinto without breaking the framework's own API. `capabilities().schema` and each run's `runtime-agreement` check exist to catch that at runtime. The overview, the runs list and the environment name a column that's missing, and never show the gap as no runs. `tests/schema_drift.rs` renames one of the runtime's columns and drops two of Spinto's own to prove it.

<a name="what-was-run"></a>
## What Was Run

The names are the checks of `scripts/verify/release.sh`, which [Release verification](../verification/release.md) explains. Each table is one Mac on one day.

### Spinto 0.2.0 on `laravel-rust` 0.4.0

25 December 2026. `release.sh` ran every check but `minimal-host`, which `scripts/verify/fresh-host.sh` ran separately with `APPLICATION=minimal`. Its verdict was `fail`: the four failures are in the table.

| What | Version | Checked by | Result |
| --- | --- | --- | --- |
| Operating system | macOS 27, Apple silicon | everything below | Run |
| Rust | 1.100.1, edition 2024 | `clippy`, `build`, `features`, `package` | Passed. 1.99 wasn't run |
| Node.js | 22.22.3 | `frontend`, `types`, `vitest` | Passed |
| Workspace tests | | `test` | Failed in that run: `adversarial_text_is_redacted_in_proportional_time`, a timing test, on a heavily loaded machine. Its file, `tests/reader_redaction.rs`, passed 14 of 14 run again by itself |
| PostgreSQL | 16.15 | `real-*`, `recovery`, `demo`, `lapsed-run`, `app`, `mcp`, `read-only` | Passed, with real workers |
| SQLite | the one `laravel-rust` bundles | `sqlite` | Passed, with a real worker |
| The `database` queue driver | | `real-queues_postgres`, `sqlite` | Passed, with a real worker |
| MySQL and MariaDB, a Redis server, Amazon SQS | | | Not run |
| Chromium | Playwright's | `preview`, `app`, `exports`, each with axe | Passed. Firefox and Safari weren't run |
| An upgrade from 0.1.0 on `laravel-rust` 0.1.4, and back | | `fresh-host.sh`, `APPLICATION=minimal` | Passed, on PostgreSQL, with the small application rewritten for each line |
| A new application from `laravel new <name> --rust` | | `laravel-new` | Blocked: the Laravel CLI for Rust wasn't installed |
| Migrations 0.1.0 shipped | | `since-release` | Failed: both of Spinto's migrations changed, to take 0.4's `Transaction` |
| Known advisories for the crate | | `audit-crate` | Blocked: `cargo audit` wasn't installed |
| Known advisories for the lockfiles | npm's list | `audit-workspace`, `audit-example` | Failed: `jsdom` and `parse5` in the workspace, `es-toolkit` and `semver` in the example |
| Linux, Windows, Laravel Cloud | | | Not run |

### Spinto 0.1.0 on `laravel-rust` 0.1.4

2 December 2026.

| What | Version | Checked by | Result |
| --- | --- | --- | --- |
| Operating system | macOS 27, Apple silicon | everything below | Run |
| Rust | 1.100.1, edition 2024 | `clippy`, `test`, `features`, `package` | Run. 1.99, the lowest version `Cargo.toml` allows, wasn't |
| Node.js | 22.22.3 | `frontend`, `vitest` | Run |
| `laravel-rust` | 0.1.4 | everything below | Run |
| PostgreSQL | 16.15 | `real-*`, `recovery`, `demo`, `app`, `mcp`, `read-only` | Run, with real workers |
| SQLite | the one `laravel-rust` bundles | `test`, `sqlite` | Run, with a real worker |
| MySQL and MariaDB | | | Not run |
| The `database` queue driver | | `real-queues_postgres`, `sqlite` | Run, with a real worker |
| The `sync` and `discard` drivers | | `test` | Run |
| The `redis` and `sqs` drivers | | the [queue measurements](../queues.md#drivers-that-dont-answer), not `release.sh` | Run only against local stand-ins that answer, refuse, stall or are slow. No Redis server and no Amazon SQS queue was used |
| Chromium | Playwright's | `preview`, `app`, `exports`, each with axe | Run. Firefox and Safari weren't |
| A new application from `laravel new <name> --rust` | | `laravel-new` | Blocked: the Laravel CLI for Rust wasn't installed on that Mac |
| A small application the script writes | | `minimal-host` | Run. It doesn't stand in for the row above |
| An upgrade from 0.1.0, and back | | `minimal-host` | Run, in that small application and on PostgreSQL |
| Known advisories | npm's and RustSec's lists | `audit-*` | Blocked: `cargo audit` wasn't installed on that Mac. npm's list had nothing for what the crate bundles, the workspace or the example |
| Linux, Windows, Laravel Cloud | | | Not run |

<a name="the-columns-spinto-reads"></a>
## The Columns Spinto Reads

The table names are configurable in `config.workflow`; these are the defaults. `capabilities().schema` reports any of these columns that are missing.

| Table | Columns |
| --- | --- |
| `workflow_runs` | `id`, `workflow`, `input`, `context`, `connection`, `queue`, `status`, `output`, `error`, `wake_at`, `leased_until`, `created_at`, `finished_at`, `purge_data` |
| `workflow_steps` | `id`, `run_id`, `kind`, `name`, `status`, `tries`, `output`, `error`, `wake_at`, `started_at`, `finished_at` |
| `workflow_waits` | `token`, `run_id`, `number`, `resumed_at` |
| `workflow_resumes` | `run_id`, `token`, `number`, `created_at` |
| `workflow_attributes` | `run_id`, `name`, `value` |

Spinto never reads `lease_token`, `unique_key` or `workflow_resumes.value`, and never writes to any of these tables.

Values Spinto interprets:

- `workflow_runs.status`: `pending`, `running`, `waiting`, `completed`, `failed`, `cancelled`. Any other value shows as unrecognized rather than failing.
- `workflow_steps.kind`: `step`, `sleep`, `wait`, `inbox`. Inbox entries are named `token #N`; unnamed sleeps are named `sleep N`.
- `workflow_steps.status`: `pending`, `completed`, `failed`.
- `workflow_runs.context`: a JSON object whose `logged` object holds the context values that may be named.
- `workflow_steps.id`: increasing, so it gives journal order.
- `workflow_runs.id`: a UUIDv7, so ID order is creation order.

<a name="runtime-behavior-spinto-relies-on"></a>
## Runtime Behavior Spinto Relies On

From `laravel-rust-workflow` 0.1.4 (`src/workflow/run.rs` and `src/workflow/database.rs`):

- A step's row is written when a try ends, not when it starts. A running step has no row.
- A failed try that will be retried leaves the step `pending`, with the try's `error` and the retry time in `wake_at`. The final failure sets `failed` and `finished_at`. A success clears `error`.
- `tries` counts the tries that reported. The defaults are 3 tries with a backoff of 10 and 60 seconds.
- A sleep is recorded `pending` with `wake_at` when it's reached, and gets `finished_at` when the run wakes.
- A wait or inbox entry is recorded `pending` when it's reached, with its timeout in `wake_at`. It completes with an output when resumed and without one when it timed out.
- When a run ends, its tokens are released (its `workflow_waits` rows are deleted), and its resumes are deleted unless the run failed and isn't purged.
- With `purge_data`, an ended run's `input` becomes `null`, its `context` `{}`, its `output` and `error` `NULL`, and its entries lose their outputs and errors. A cancelled run keeps its reason.
- `laravel::workflow::find` returns `RunInfo` with the run's status, error, output, times, attributes and entries (kind, name, status, tries, error, times, timed out). It doesn't return input, context, queue or entry outputs. `workflow:show --json` prints the same `RunInfo`.

<a name="what-the-runtime-doesnt-record"></a>
## What the Runtime Doesn't Record

Spinto shows these as `unsupported` or `unavailable`, with the reason, and never fills them in:

- The start and end times and errors of tries before the last one.
- Tries that a stopped worker never reported.
- Which step a running run is in, until that step's try ends.
- When a value was delivered to a wait, once the run has ended.
- The next step of an unfinished run.
- Which workflow types the application registers: registration uses `inventory` with private fields.
- Whether a purged run's wait was resumed or timed out, when it ended after its timeout.

<a name="known-runtime-issues"></a>
## Known Runtime Issues

- `StepInfo::timed_out()` is `true` for every completed wait of a purged run, including resumed ones, because purging deletes the outputs it checks. Spinto infers the outcome from the times instead. When they can't tell, the wait is `unknown`, its entry's `endedBy` is `unavailable`, and its `timedOut` is absent.

<a name="checking-a-new-version"></a>
## Checking a New Version

Before supporting a new `laravel-rust` version:

1. Compare `workflow_tables` in `laravel-rust-database-macros/src/tables.rs` with the table above.
2. Read the changes to `laravel-rust-workflow/src/workflow/database.rs` and `run.rs` for anything that changes when rows are written.
3. Update `Cargo.lock` and run `scripts/verify/release.sh <evidence-dir>`. It runs `tests/reader_sqlite.rs` against the framework's own store and `tests/reader_postgres.rs` against runs a real worker ran, and compares each one's records with the runtime's own.
4. Add the version and what was run to the two tables above. `release.sh` fails while the first one lacks the version in `Cargo.lock`.
