# Observations

- [Introduction](#introduction)
- [What Spinto records](#what-spinto-records)
- [Installing the tables](#installing-the-tables)
- [Configuration](#configuration)
- [Recording never slows a job](#recording-never-slows-a-job)
- [Queue workers](#queue-workers)
- [Retention](#retention)
- [How runs use observations](#how-runs-use-observations)
- [Reading observations](#reading-observations)
    - [Paging through job attempts](#paging-through-job-attempts)
- [Traces](#traces)
- [What the observer can't see](#what-the-observer-cant-see)
- [Testing](#testing)

<a name="introduction"></a>
## Introduction

The workflow runtime keeps one row per journal entry and overwrites it on every try. It forgets earlier tries' errors and times, it doesn't count a try that a killed worker cut short, and it keeps no history of queued jobs or list of workers. Spinto records those things itself, from the moment it is installed, through the runtime's public hooks:

- `JobProcessed` and `JobFailed` listeners record each job attempt a worker settles.
- A `tracing` layer, added with `app.logging().layer(..)`, reads the runtime's `job`, `workflow` and `step` spans and its "will be tried again" warning, and records each advance and each step try.
- `RunCompleted`, `RunFailed` and `RunCancelled` listeners record how each run ended.
- A tick in each `queue:work` process records that the worker is alive.

The provider registers all of it. Spinto never replaces the application's trace exporter, never calls `tracer_provider`, and never reads the runtime's private state.

<a name="what-spinto-records"></a>
## What Spinto records

Two tables hold everything. Rows are only inserted, never updated, except a worker's `last_seen_at`.

`spinto_observations`, keyed by (`kind`, `subject`, `part`, `attempt`, `at`):

| `kind` | `subject` | `part` | `attempt` | Other columns |
| --- | --- | --- | --- | --- |
| `job-attempt` | `connection:job_id` | empty | the job attempt | `name`, `queue`, `outcome` as the queue reports it, `duration_ms` |
| `job-failed` | `connection:job_id` | empty | the job attempt | `name`, `queue`, `error_line` |
| `advance` | the run ID | empty | 0 | `job`, `job_attempt`, `name` (the workflow), `outcome`, `duration_ms` |
| `step-started` | the run ID | `step:name` | the try | `job`, `job_attempt`, `name` |
| `step-try` | the run ID | `step:name` | the try | `job`, `job_attempt`, `name`, `outcome` (`succeeded`, `retrying` or `failed`), `duration_ms`, `error_line` |
| `run-ended` | the run ID | empty | 0 | `name`, `outcome` (`completed`, `failed` or `cancelled`), `error_line` |

Every row may carry a `trace_id`. Every `error_line` is the error's first line after the same redaction the pages apply, so no credential reaches the table.

`spinto_worker_sightings`, keyed by (`host`, `pid`, `started_at`), holds each worker process's connection, queues and `last_seen_at`.

<a name="installing-the-tables"></a>
## Installing the tables

Spinto ships its migrations and registers them from its provider, so the application's own `migrate` creates both tables:

```shell
cargo run -- migrate
```

Until the tables exist, the observer drops what it records and logs a warning at most once a minute. Jobs and workflows run as usual, and run pages show an `observations` evidence check that says the table couldn't be read.

<a name="configuration"></a>
## Configuration

| Variable | Default | What it does |
| --- | --- | --- |
| `SPINTO_RETENTION_DAYS` | `7` | How many days `spinto:prune` keeps observations and worker check-ins. |
| `SPINTO_TRACE_URL` | unset | A trace viewer's page for one trace, with `{trace_id}` where the ID goes, such as `http://localhost:16686/trace/{trace_id}`. |

The flush interval (2 seconds), the buffer size (10,000 observations) and the check-in interval (30 seconds) are fixed.

<a name="recording-never-slows-a-job"></a>
## Recording never slows a job

The listeners and the layer do no I/O. Each observation goes into a bounded buffer in the process's memory, under a lock held for one push. When the buffer is full, the observation is dropped and counted.

A tick named `spinto:observations` runs every 2 seconds in the server, in every `queue:work` process and in every command that runs ticks. It writes the buffer with `insert or ignore`, 500 rows at a time, so writing the same observation twice keeps one row. When a write fails, for example because the table is missing, that batch is dropped and counted. Drops are logged at `warn`, at most once a minute, with the count and the last error. The tick also runs when the process shuts down. A one-off command such as `workflow:cancel` runs no ticks, so its listeners write their observation right away.

A worker killed with SIGKILL loses at most the last two seconds of observations. A step try that started within those two seconds then leaves no `step-started` row, and its run shows the gap rather than a try it can't prove.

<a name="queue-workers"></a>
## Queue workers

Each `queue:work` process checks in when it starts and every 30 seconds after, under the tick name `spinto:check-in`. A worker counts as not seen once its last check-in is more than 60 seconds old: it stopped, was killed, or stalled. The workers list is Spinto's own observation; the runtime keeps no list of workers.

<a name="retention"></a>
## Retention

`spinto:prune` deletes observations whose `at` and check-ins whose `last_seen_at` are older than `SPINTO_RETENTION_DAYS`. Spinto schedules it hourly, so it runs wherever the application runs `schedule:work` or `schedule:run`. Run it by hand with:

```shell
cargo run -- spinto:prune
```

Throughput windows start no earlier than retention does, and say so in their `aggregation`.

<a name="how-runs-use-observations"></a>
## How runs use observations

The reader merges what Spinto observed into every run it returns, to the pages and to MCP alike:

- **Tries.** A step's earlier tries take their times and redacted errors from `step-try`. A try backed by an observation has `source: observation` and `startedAt`, the time of its `step-started`, which the store doesn't keep; the last try keeps the store's outcome and error. A counted try Spinto never saw stays unrecorded and says why.
- **Tries a worker cut short.** A `step-started` with no `step-try` in the same job attempt is `interrupted` once that job attempt ended (the queue settled it, the same job ran again, or something else advanced the run) or once the run's lease lapsed. It goes before the counted try that repeated it, with the same number, because the runtime doesn't count it. Before then it is running, and an unfinished run's frontier names the step. Its timeline event keeps when that job attempt was first seen to have ended, as `earlier.until`, so a replay shows the try as started, not cut short, until then.
- **Timeline.** Observed tries, advances and earlier run endings join the timeline with `source: observation`. A step with counted tries Spinto never saw gets a `gap` event instead of tries joined across the hole.
- **Rerun entries.** `workflow:retry` deletes a failed entry, and its rerun counts from 1 again. Tries up to the one that failed for good before the new entry began belong to the deleted entry, so they stay in the timeline and out of the new entry's tries.
- **Evidence.** An `observations` check passes with what was merged, is `notRun` when Spinto observed nothing of the run, and is `blocked` when the table can't be read or held more than Spinto reads. `facts.observation` says the same about coverage, apart from the merge.

Activity also uses the clock and the waits table: a waiting run whose wake time passed is `overdue`, a waiting run whose value a resume delivered (`workflow_waits.resumed_at` is set) is `awaitingWorker`, and a running run whose `leased_until` passed is `leaseLapsed`.

<a name="reading-observations"></a>
## Reading observations

`spinto::workflows::Reader` reads them, and `src/contracts/observations.rs` defines the records:

| Method | Record | What it holds |
| --- | --- | --- |
| `job_attempts(&JobFilters)` | `Paginated<JobAttempt>` | Settled job attempts, newest first, with the runs each advanced. |
| `job_throughput(range)` | `JobThroughput` | Attempts in a window by name and outcome, attempts per minute, and duration percentiles. |
| `job(job)` | `JobHistory` | One job's attempts in order, including numbers Spinto never saw, its final error, and its run links. |
| `workers()` | `Workers` | Every worker's check-in and whether it is still seen. |
| `attempt_tree(run_id)` | `AttemptTree` | A run's job attempts, the advance in each, and the step tries in each advance. |

Job names, workers' hosts and queues, and error lines go through the payload policy's value patterns before they're shown, so a credential in one reads `[redacted]`. A `name` filter that the patterns would change matches nothing, so it can't confirm a guess.

The MCP server offers the same records through `list_job_history`, `inspect_job`, `list_queue_workers` and `inspect_run_attempts`. `inspect_workflow_run` and `inspect_workflow_step` include observed tries because the reader merges them.

A job that `queue:retry` puts back on its queue counts its attempts from 1 again, so one job can have two attempts with the same number. Spinto shows both, on the lists and in the attempt tree, and `job(job)` puts the attempts in the order they ended.

A job attempt's `error` says what is known of it:

| `error` | When |
| --- | --- |
| A value | The job failed for good on this attempt, and Spinto observed it. |
| `unknown` | The job failed for good on this attempt, and Spinto has no observation of the error. |
| `unsupported` | The attempt failed and the job was tried again. The queue's event for that carries no error. |
| `none` | The attempt didn't fail. |

Each of these reads is bounded, and says so in `bounds` when a limit cut it. [Every limit](architecture/reader.md#every-limit) is listed with the reader's.

<a name="paging-through-job-attempts"></a>
### Paging through job attempts

Pass a page's `nextCursor` as `cursor` to get the next one. The pages together hold every attempt exactly once, however many ended at the same time, with any filters and any page size from 1 to 100:

- The list is ordered by when the attempt ended, then by job, then by attempt number, all descending. No two attempts have the same three, and the next page starts at the first attempt after the last one shown, in that same order.
- `nextCursor` is opaque text that starts with `v1.`. Anything else is refused, with a message that says to start from the first page: the page shows it in place of the list, an MCP answer has `isError`, and `Reader::job_attempts` returns an error whose status is `422`. That includes the cursors of Spinto 0.1.0, which were a time alone and lost attempts that ended at the same time.

The list keeps changing while you page through it:

| While you page | What you see |
| --- | --- |
| A worker settles another job | It's newer than the pages you've read, so it isn't on the pages to come. Start again from the first page to see it. |
| The observer writes an attempt late, as it does up to two seconds after the attempt ended | It's on the page its time belongs to, if that page is still to come. |
| `spinto:prune` deletes attempts | They're missing from the pages to come. |
| You filter by `range` | The range counts back from the moment each page is read, so attempts at its old end can leave it. |

The cursor carries a time, so it only works while the connection can send that time back. If you lower `time_precision` below the precision the attempts were stored with, the first page shows, has no `nextCursor`, and says which setting to change. Spinto refuses an earlier cursor with the same words. Set `DB_TIME_PRECISION` back to 6, its default, or `time_precision` on a connection of your own, to page on.

The Traces page and `list_job_history` read the same pages. No report exports job attempts. Runs, failed jobs and batches page by their tables' primary keys, which are unique on their own.

<a name="traces"></a>
## Traces

When the application exports traces, each observation keeps the trace ID of the span it came from, read from the current OpenTelemetry context. With `SPINTO_TRACE_URL` set, job attempts and the attempt tree link to the trace viewer. Without a trace ID, or without the URL, the record says tracing isn't configured rather than showing an empty link.

<a name="what-the-observer-cant-see"></a>
## What the observer can't see

- Anything before Spinto was installed, or older than the retention window.
- Processes that don't register Spinto's provider, and jobs on the `sync` connection.
- A job payload a worker couldn't decode, which fires no job event.
- The error of a try that failed for good, beyond the one the entry keeps: the runtime logs a warning only for tries it will retry.
- When the runtime scheduled each retry. Spinto records when each try ended.
- Which process ran a step try: observations name the job attempt, not the worker.

<a name="testing"></a>
## Testing

`tests/pagination.rs` reads every page size from 1 to 100 over tied times and compares the pages with the table, on SQLite and, with `SPINTO_PAGINATION_DATABASE_URL`, on PostgreSQL. `tests/read_bounds.rs` covers each limit, `tests/observations_derive.rs` covers the rules, and `tests/observations_sqlite.rs` the tables, the prune command and the missing-table path. `tests/observations_postgres.rs` kills a real worker with SIGKILL in the middle of a step, starts another, and checks the reader and the MCP tools against the result. It needs PostgreSQL and the example binary:

```shell
cargo build
SPINTO_OBSERVATIONS_DATABASE_URL=postgres://127.0.0.1/spinto_observations \
    cargo test --test observations_postgres -- --ignored --nocapture
```

With `SPINTO_WRITE_FIXTURES=1` it rewrites `tests/fixtures/observations.*.json`. The fixtures replace the machine's hostname with `worker-host`.
