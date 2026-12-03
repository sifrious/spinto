# Queues

- [Introduction](#introduction)
- [Queue Depth](#queue-depth)
    - [Drivers That Don't Answer](#drivers-that-dont-answer)
- [Failed Jobs](#failed-jobs)
    - [Hidden Context](#hidden-context)
    - [Laravel Cloud's Failed Jobs](#laravel-clouds-failed-jobs)
- [Batches](#batches)
    - [Evidence Checks](#evidence-checks)
- [Commands](#commands)
- [Capabilities](#capabilities)
- [MCP Tools](#mcp-tools)
- [Configuration](#configuration)
- [Tests and Fixtures](#tests-and-fixtures)

<a name="introduction"></a>
## Introduction

`spinto::queues::Queues` reads what the queue runtime already keeps and returns `spinto.v1` records (`src/contracts/queues.rs`, mirrored in `resources/js/contracts/queues.ts`). It only reads, and Spinto stores nothing about queues:

```rust
use spinto::contracts::queues::FailedJobFilters;
use spinto::queues::Queues;

let queues = Queues::new();

let depths = queues.depths().await;
let failed = queues.failed_jobs(&FailedJobFilters::default()).await?;
let batch = queues.batch("01a2351e-104c-7291-903b-66490fac79ed").await?;
```

| Record | Read from |
| --- | --- |
| `QueueDepth` | `QueueManager::sizes(connection, queue)` |
| `FailedJobs` | The table `config.queue.failed` names, `failed_jobs` by default |
| `BatchSummary`, `BatchDetail` | The tables `config.queue.batches` names, `job_batches` and `job_batch_jobs` by default, and `laravel::queue::find_batch` |
| `QueueCapabilities` | All of the above, plus the environment Laravel Cloud and OpenTelemetry read |

Every record carries `provenance`. Its `store` is the `config.queue` entry it came from, such as `queue.connections.database`, `queue.failed` or `queue.batches`. Its `source` is `runtimeApi` for sizes and `queueStore` for table rows.

<a name="queue-depth"></a>
## Queue Depth

`depths()` asks each connection in `config.queue.connections` about its own queue. The runtime can't list every queue in use, so `depth(connection, queue)` counts any other queue by name.

Each `QueueDepth` has `pending`, `delayed` and `reserved` counts, the `oldestPendingAt` time, its age in `oldestPendingAgeMs`, and an `accuracy`. Spinto shows `0` only when the driver counted zero. A value the driver didn't report is a `Known` absence with a reason:

| Driver | Counts | Oldest pending job |
| --- | --- | --- |
| `database` | exact | yes, or `none` when nothing is pending |
| `redis` | exact | yes, or `none` when nothing is pending |
| `sqs`, `cloud` | approximate, from SQS's `ApproximateNumberOf…` attributes | `unsupported`: SQS doesn't say |
| `sync`, `discard` | `unsupported`: these drivers keep no jobs | `unsupported` |
| A custom driver that returns `None` | `unsupported` | `unsupported` |
| A driver whose Cargo feature isn't compiled, such as `redis` without `redis` | `unsupported` | `unsupported` |
| A driver that doesn't answer, and hasn't since the application started | `unknown` | `unknown` |

**A zero from SQS can be a missing count.** The `sqs` driver in `laravel-rust-queue` 0.1.4 turns an attribute that's missing from SQS's answer, or that isn't a number, into 0. Spinto gets that 0 as the driver's answer and can't tell it from a real one, so it shows it as approximate, like every SQS count. The `cloud` driver counts the same way.

The `sync` and `discard` connections answer `sizes` with zeros the runtime makes up, so Spinto never asks them and never shows those zeros.

<a name="drivers-that-dont-answer"></a>
### Drivers That Don't Answer

A driver that's down never takes the queues page with it. `depths()` asks every driver at once and waits 2 seconds at most, however many connections there are. What isn't answered by then is cancelled.

Each `QueueDepth` says what came of asking, in `probe`:

| `probe.state` | What the counts are |
| --- | --- |
| `fresh` | The driver's answer to this read, or one that was at most a second old when the read asked. The read ends when its slowest driver has answered, so the counts can be up to 3 seconds old by then. `lastSuccessAt` is their time |
| `stale` | The driver's last answer. It hasn't answered since: `lastSuccessAt` says when the counts are from, `reason` why there are no newer ones |
| `unavailable` | Nothing. The driver doesn't answer, and Spinto has no earlier counts of it |
| `unsupported` | Nothing. The driver keeps no jobs, doesn't count them, or isn't compiled |
| `notAsked` | Nothing. Spinto ran out of time before this one could answer, or leaves its connection alone. The next read asks, or has the answer |

`askedAt` is the last question, and `answeredAt` its answer, or `null` while there is none. `reason` is one of `timedOut`, `failed`, `outOfTime`, `paused`, `noRoom`, `notCompiled`, `keepsNoJobs` and `doesNotCount`, and `detail` is that reason as a sentence. A driver's own error can name hosts, accounts and roles, so it goes to the application's log at `warn`, redacted, and never to a page, a report or an MCP answer.

To keep a driver that's slow or down from being asked over and over:

- Readers at the same time share one question. Two people with the queues page open don't double the calls.
- An answer is reused for 1 second.
- After a failure, Spinto leaves the driver alone for 5 seconds, then 10, 20 and 40, up to a minute. The next answer clears the pause.
- The pause is the connection's. While it lasts, naming a queue Spinto hasn't asked for, in `depths_and`, `depth` or the MCP tool `list_queues`, asks nothing: that row is `notAsked` with the reason `paused`. A queue that answered last time still gets one question of its own, and so does the connection's own queue when its own pause ends.
- One question ends a pause, however many readers there are and however many queues they name. A read waits up to a quarter of a second for it. When the driver answers it, the same read asks for the other queues, and otherwise they stay as they were.
- An error about one queue while another one answers pauses only that queue. So a read that names a queue asks for the connection's own queue too, `depth` included, and an error waits for that answer before it counts as the connection's.
- A driver whose last question failed is asked again in the background. A read waits a quarter of a second for it, shows what Spinto has, and the next read has the answer.
- One read asks at most 16 drivers at once, and the others as those finish.
- For each connection, Spinto remembers its own queue and 256 named ones. The one it asked for longest ago makes way for a new one. One that holds the last counts of a driver that's down makes way last, and only when nobody has named it for 5 minutes or the connection has answered since. When all 256 are kept, a new name is `notAsked` with the reason `noRoom`. How many names one call takes is a limit of `list_queues`, not of this.

Three things follow that are worth knowing while you're looking at an outage:

- A driver that has recovered can read as `stale` or `unavailable` for up to a minute, until its pause ends and it's asked again. `askedAt` says when that last was.
- The pause starts with the first question that fails. Until then every new name is asked, and only each read has a limit, not the connection: many readers that name new queues at that moment all get their questions out.
- The framework has no error type for a driver it was built without, so `notCompiled` is recognised from the framework's error text. A framework upgrade can change that text, and such a connection would then read as `failed`. Spinto's tests ask the framework itself and fail when that happens.

The budget for the queues page is 2.5 seconds for the first read after a driver stops answering, half a second while it stays down, and for the environment page nothing at all, because it asks no driver. These are the measurements it comes from, on one Mac with a development build and stand-ins for Redis and SQS that answer, refuse or never answer. They compare versions; they don't promise what your drivers do:

| Connections | Never answering | Page | 0.1.0, p50 / p95 / p99 | Now, p50 / p95 / p99 |
| --- | --- | --- | --- | --- |
| 1 | 0 | queues | 1.2 / 1.4 / 1.6 ms | 0.8 / 0.9 / 1.2 ms |
| 5 | 0 | queues | 2.9 / 3.4 / 3.8 ms | 1.1 / 1.7 / 2.8 ms |
| 10 | 0 | queues | 5.0 / 5.4 / 5.6 ms | 1.4 / 1.7 / 1.9 ms |
| 5 | 3 | queues, first read | 7.17 / 7.17 / 7.17 s | 2.01 / 2.01 / 2.01 s |
| 10 | 6 | queues, first read | 18.03 / 18.04 / 18.04 s | 2.02 / 2.04 / 2.04 s |
| 5 | 3 | queues, read every 5 seconds for 2 minutes | not measured: 7.17 s is what every read takes | 7 ms / 0.26 s / 2.01 s |
| 10 | 6 | queues, read every 5 seconds for 2 minutes | not measured: 18.03 s is what every read takes | 6 ms / 0.26 s / 2.03 s |
| 10 | 6 | environment | 18.03 / 18.05 / 18.05 s | 2.1 / 5.5 / 5.5 ms |

The rows with no driver down read back to back, so "now" mostly reuses an answer. A driver that answers in half a second was asked 210 times by 10 people reading 20 times each. The same reads now reach it twice.

Spinto keeps the last answer for each connection and queue in the process's memory: at most 256 of each connection besides its own queue, one set per application, gone when it stops. Nothing is written to a table or a cache store, so two server processes each ask for themselves.

<a name="failed-jobs"></a>
## Failed Jobs

`failed_jobs(&filters)` lists the failed job table's rows, newest first, 25 to a page and at most 100. Filter by `connection` and `queue`, and pass the previous page's `nextCursor` as `cursor`. `total` counts up to 10,000 matching rows and is `unknown` beyond that.

Each `FailedJob` has:

- `id`, the row's ID, and `jobId`, the ID that `queue:failed`, `queue:retry` and `queue:forget` use.
- `name`, the payload's `display_name`, or `job` when there is no display name. Like a batch's name, a worker's host and queues, and every job name the job history shows, it goes through the payload policy's value patterns, so a credential in it reads `[redacted]`.
- `error`, through the reader's redaction (see [Security](security.md#redaction)): the first line, the redacted message, and its pointers.
- `payload`, the job's payload redacted the way a run's input is. `SPINTO_PAYLOADS=hidden` hides it.
- `contextKeys`, the names of the dispatching context's logged values. Their values are removed, as they are for runs, and a name that looks like a credential reads `[redacted N]`, as a payload key does.
- `batchId`, when the job belonged to a batch. It matches a member's `jobId` in that batch.

When `config.queue.failed` is `FailedJobs::Discard`, the page is `unsupported`: the application keeps no failed jobs.

<a name="hidden-context"></a>
### Hidden Context

`laravel::context::add_hidden` values travel in each job's payload in clear text, under `hidden_context`. Spinto removes every `hidden_context` key, at any depth, before redaction, so neither the names nor the values appear in a page, a fixture or an MCP result. `tests/queues_derive.rs` and `tests/queues_postgres.rs` check this against a real payload.

<a name="laravel-clouds-failed-jobs"></a>
### Laravel Cloud's Failed Jobs

Jobs that fail on the `cloud` connection are kept by Laravel Cloud, never in the failed job table. When the application has a `cloud` connection, `FailedJobs.cloud` links to Laravel Cloud, and filtering by that connection returns an `unsupported` page that says so instead of an empty list.

<a name="batches"></a>
## Batches

`batches(&filters)` lists `job_batches` newest first. Batch IDs are UUIDv7, so the cursor is the last ID shown. `batch(id)` reads one batch and its members from `job_batch_jobs`, up to 1,000. `membersByStatus` counts every member.

A batch's `state` is `cancelled` when `cancelledAt` is set, `finished` when `finishedAt` is set, and `inProgress` otherwise. `pendingJobs` counts the jobs still to run, so a finished batch has none. The runtime's own `pending_jobs` counts a failed job until a retry of it succeeds; Spinto subtracts `failedJobs` from it. `processedJobs` counts the jobs that succeeded or were skipped, so `totalJobs` is `processedJobs + pendingJobs + failedJobs`. A batch finishes when every job that hasn't failed has succeeded. A batch dispatched without `allow_failures()` is cancelled at its first failure.

<a name="evidence-checks"></a>
### Evidence Checks

`BatchDetail.evidence` holds two checks, in the same style as a run's:

| Check | Pass when |
| --- | --- |
| `runtime-agreement` | `laravel::queue::find_batch` returns the same name (compared as Spinto shows it, after the value patterns), counts, and created, cancelled and finished times as the row. Its pending count is `pendingJobs + failedJobs` |
| `members-agreement` | There is one member row per job, `pendingJobs` equals the pending members, and `failedJobs` equals the failed members |

A worker can settle a member between two reads, so Spinto reads an unfinished batch once more before it reports a failed check. A batch with more than 1,000 members adds a `member-limit` check marked `blocked`.

<a name="commands"></a>
## Commands

Spinto is read-only. Each record lists the Artisan-style commands that apply as disabled `actions`, with the command in `cliEquivalent`:

| Command | Shown |
| --- | --- |
| `queue:retry <job ID>` | On each failed job |
| `queue:forget <job ID>` | On each failed job |
| `queue:retry all`, `queue:flush` | On the failed job list, when the application keeps failed jobs |
| `queue:retry <Laravel Cloud failed jobs URL>` | On the failed job list, when the application has a `cloud` connection |
| `queue:retry-batch <batch ID>` | On a batch with failed jobs that isn't cancelled. The runtime refuses to retry a cancelled batch |
| `queue:prune-batches --hours=24` | On a finished batch |
| `queue:prune-batches --cancelled=24` | On a cancelled batch |

<a name="capabilities"></a>
## Capabilities

`Capabilities.queues`, which `Reader::capabilities()` and `get_runtime_capabilities` return, says what this deployment can show. Each entry that isn't supported says why:

| Field | Meaning |
| --- | --- |
| `sizes` | Each connection's driver and how it counts. No driver is asked: `accuracy` comes from the driver's kind, or from its last answer when the queues have been read, and `probe` says which. A driver that hasn't been asked since the application started is `notAsked`, and `stale` without a `reason` only means its answer is more than a second old |
| `failedJobs` | The failed job table and its schema check, or `unsupported` for `FailedJobs::Discard` |
| `cloudFailedJobs` | The Laravel Cloud link when there is a `cloud` connection |
| `batches` | The batch tables and their schema check |
| `jobHistory` | Whether Spinto's own tables exist with the columns this version reads: `spinto_observations`, which job history comes from, and `spinto_worker_sightings`. Job history is `unsupported` only when the first one is missing or lacks a column; the schema check names what either lacks. No driver keeps a job after it succeeds, so job history needs Spinto's observer |
| `tracing` | The OpenTelemetry endpoint variable that configures a trace exporter, from `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` or `OTEL_EXPORTER_OTLP_ENDPOINT`, unless `OTEL_SDK_DISABLED=true` or `OTEL_TRACES_EXPORTER=none`. Spinto can't see whether the application was compiled with the `opentelemetry` feature |
| `platform` | `laravelCloud` when `LARAVEL_CLOUD=1` is set or a `cloud` connection exists, which is what Laravel Cloud's managed queues add, and `selfHosted` otherwise. `signals` lists what was seen |

<a name="mcp-tools"></a>
## MCP Tools

The queue tools are read-only and redact exactly as the pages do. They read what the application keeps. The Laravel Cloud MCP server covers what Laravel Cloud manages, such as managed-queue failed jobs, pausing and clearing queues, and logs.

| Tool | Reads |
| --- | --- |
| `list_queues` | Every connection's own queue with its counts. `queues` adds up to 20 others as `connection:queue`, such as `database:emails`. Each answer carries `probe`, and the text marks a stale count `STALE` with its time |
| `list_failed_jobs` | Failed jobs, filtered by `connection` and `queue`, paged by `cursor` and `limit`. Payloads are left out unless `payloads` is `true` |
| `inspect_batch` | One batch by `batch_id`, with its members, commands and evidence checks |

<a name="configuration"></a>
## Configuration

| Variable | Default | Meaning |
| --- | --- | --- |
| `SPINTO_CLOUD_URL` | `https://cloud.laravel.com` | Your environment's page in Laravel Cloud, so links open there instead of on the dashboard's home page. Must start with `https://`, or the boot stops |

Spinto reads the queue connections, the failed job table and the batch tables from `config.queue`, so no other setting is needed.

<a name="tests-and-fixtures"></a>
## Tests and Fixtures

`tests/queues_derive.rs` tests the pure functions in `src/queues/derive.rs`. `tests/queues_postgres.rs` runs the example's `demo:batch` command on PostgreSQL with a real `queue:work`. Before the worker starts, in the middle of the batch, and after it, the test compares every record with the raw rows, with `queue:failed` and with `find_batch`, and then reads the same records over MCP:

```shell
cargo build
SPINTO_QUEUES_DATABASE_URL=postgres://127.0.0.1/spinto_queues_test \
    cargo test --test queues_postgres -- --ignored --nocapture
```

The test drops every table in that database. With `SPINTO_WRITE_FIXTURES=1`, it rewrites `tests/fixtures/queues.*.json` and `tests/fixtures/capabilities.json`, which `tests/queues_fixtures.rs` round-trips. The fixtures prove presentation only, never runtime compatibility.
