# The Reader

- [Introduction](#introduction)
- [Choosing the Store](#choosing-the-store)
- [Errors](#errors)
- [Derived Fields](#derived-fields)
    - [Activity](#activity)
    - [The Current Entry](#the-current-entry)
    - [Attempts](#attempts)
    - [Durations](#durations)
    - [The Timeline](#the-timeline)
    - [Waits](#waits)
    - [The Execution Graph](#the-execution-graph)
- [Payloads and Redaction](#payloads-and-redaction)
- [Queries](#queries)
    - [Lists](#lists)
    - [The Overview](#the-overview)
    - [Definitions](#definitions)
    - [Indexes and Full Scans](#indexes-and-full-scans)
- [Limits](#limits)
    - [Long Journals](#long-journals)
    - [Every Limit](#every-limit)
- [The Facts of a Run](#the-facts-of-a-run)
- [Evidence Checks](#evidence-checks)
- [Provenance](#provenance)
- [Tests and Fixtures](#tests-and-fixtures)

<a name="introduction"></a>
## Introduction

`spinto::workflows::Reader` turns the workflow runtime's records into `spinto.v1` contracts (`src/contracts/mod.rs`). It only reads. Spinto never inserts, updates, or deletes a row in a `workflow_*` table.

Laravel for Rust has no public API to list runs, so the reader queries the `database` workflow store's five tables directly, using the connection and table names in `config.workflow`. For one run, it also calls `laravel::workflow::find` and reports whether the two agree.

```rust
use spinto::workflows::Reader;
use spinto::contracts::RunFilters;

let reader = Reader::new();
let page = reader.runs(&RunFilters::default()).await?;
let detail = reader.run("01a234c7-65e3-7c96-8b40-f1ee6d1bd59e").await?;
```

Every method reads `config.workflow` and the `SpintoConfig` section when it runs, so a `Reader` is cheap to make per request. `Reader::at(timestamp)` measures elapsed times and "still in the future" from a fixed time instead of `laravel::now()`.

The code is in five files:

| File | What it does |
| --- | --- |
| `src/workflows/store.rs` | The `select` queries and the schema check. |
| `src/workflows/derive.rs` | Pure functions from rows to contracts. No I/O. |
| `src/workflows/redaction.rs` | The payload policy. |
| `src/workflows/facts.rs` | What a run's records prove, and what they're missing. |
| `src/workflows/reader.rs` | Store resolution, filters, the overview, evidence checks. |

<a name="choosing-the-store"></a>
## Choosing the Store

The reader reads `config.workflow.default` and looks it up in `config.workflow.stores`:

- `StoreConfig::Database`: the reader uses `connection` (`None` means the default connection) and the five table names.
- `StoreConfig::Memory` or `StoreConfig::Custom`: listing isn't possible. `capabilities().listing` is `unsupported`, and `runs`, `failures`, `waiting`, `overview` and `definitions` return `ReaderError::ListingUnsupported`. `run(id)` still works through `laravel::workflow::find`, with `source: runtimeApi` on every record. That API returns no input, context, step outputs or queue, so those fields are `unsupported`.

<a name="errors"></a>
## Errors

Methods return `laravel::Result`. When the reader can't answer for a reason a page should explain, the error wraps a `ReaderError`:

```rust
match reader.runs(&filters).await {
    Err(error) => match error.downcast_ref::<ReaderError>() {
        Some(ReaderError::ListingUnsupported { store, driver }) => { /* explain */ }
        Some(ReaderError::Schema { missing }) => { /* list the missing columns */ }
        _ => return Err(error),
    },
    Ok(page) => { /* render */ }
}
```

| Variant | HTTP status | When |
| --- | --- | --- |
| `ListingUnsupported` | 501 | The default store isn't a database store. |
| `StoreMissing` | 503 | `config.workflow.default` names a store that isn't defined. |
| `Schema` | 503 | A query failed and the schema check found missing tables or columns. |
| `InvalidFilter` | 422 | A range other than `1h`, `24h`, `7d`, `30d`, `all`, an attribute filter without `=`, or a cursor that isn't from a previous page. The message never repeats the cursor. |

A missing table never panics. `capabilities()` always answers, with the missing columns in `schema.missing`.

<a name="derived-fields"></a>
## Derived Fields

Everything here is in `src/workflows/derive.rs` and is tested against rows a real worker wrote (`tests/fixtures/store-rows/`).

<a name="activity"></a>
### Activity

The runtime's `waiting` status covers three situations. The run's pending entry tells them apart:

| `workflow_runs.status` | Pending entry | `activity` |
| --- | --- | --- |
| `pending` | | `queued` |
| `running` | | `running` |
| `waiting` | a `sleep` | `sleeping` |
| `waiting` | a `wait` or `inbox` | `awaitingResume`, or `awaitingWorker` once a resume delivered the value |
| `waiting` | a `wait` or `inbox`, and Spinto couldn't read whether its value arrived | `unknown` |
| `waiting` | a `step` with `tries > 0` and `wake_at` | `retryScheduled` |
| `waiting` | none of these | `unknown` |
| `completed`, `failed`, `cancelled` | | `finished` |
| anything else | | `unknown` |

<a name="the-current-entry"></a>
### The Current Entry

- An unfinished run is at its pending entry whose `wake_at` equals the run's `wake_at`, else its first pending wait, else its last pending entry.
- A failed run is at the entry that failed last, so `failures` shows where. An entry that failed earlier may have been caught.
- Otherwise the run is at the entry it reached last (latest `started_at`, then journal order).

A running run has no row for the step it's running: the runtime writes a step's row when a try ends. Its current entry is the last one recorded, and its frontier says a step may be running but isn't recorded yet.

`tries` is the current entry's try count when it's a step. `failure` is the first line of the run's error: a failed run's error, or a cancelled run's reason.

<a name="attempts"></a>
### Attempts

The runtime keeps a try count and the last failed try's error per step. A step with `tries = n` has attempts `1..n`:

- Attempts `1..n-1` failed, or there would be no attempt `n`. Their errors and times are `unsupported`, and their `source` is `derived`.
- Attempt `n` takes its outcome from the entry: `succeeded` when completed, `failedFinal` when failed, `failedWillRetry` when pending with an error. Its `retryAt` is the entry's `wake_at`.

The reader never invents an attempt time. A try that a killed worker never reported isn't counted by the runtime, so it isn't an attempt here either: the welcome-pack step in `tests/fixtures/store-rows/06-finished.jsonl` ran twice and has `tries = 1`.

<a name="durations"></a>
### Durations

- An entry's duration is `finished_at - started_at`. `started_at` is when the run first reached the entry, so a retried step's duration includes the backoff between tries.
- A run's duration is `finished_at - created_at` once it has ended (`durationIsFinal: true`), and the time elapsed since `created_at` until then.

<a name="the-timeline"></a>
### The Timeline

The timeline has one event per stored time, and each event's `field` names the column it came from, such as `workflow_steps.finished_at`:

- `runCreated` from `workflow_runs.created_at`.
- `entryReached` from each entry's `started_at`.
- `entryCompleted` or `entryFailed` from each entry's `finished_at`.
- `retryScheduled` from a pending step's `wake_at`.
- `sleepScheduled` when a sleep is reached, and `entryCompleted` when it wakes, with how late it woke.
- `waitResumed` or `waitTimedOut` when a wait or inbox entry ends.
- `runCompleted`, `runFailed` or `runCancelled` from `workflow_runs.finished_at`.

Events are ordered by time, then by journal order. A time still in the future, such as a pending retry or a wait's timeout, is a `scheduled` event and is never shown as having happened.

An event a later record changed carries `earlier`: the `kind`, `label` and `detail` it had `until` that record arrived. An abandoned entry's event read as pending, with its timeout or wake time, until the run ended, and an interrupted try was a started try until an observation showed its job attempt had ended. Only the run page's replay reads `earlier`, for frames before `until`; the live view shows the event itself.

<a name="waits"></a>
### Waits

There is one `WaitCondition` per wait or inbox entry, and one per token the run owns in `workflow_waits` without having reached its wait (`claimed`). A delivered value the run hasn't read yet is `resumed`, with `resumedAt` from `workflow_resumes.created_at`. The store deletes resumes when a run ends, so a finished run's `resumedAt` is `unavailable`, and the entry's `finished_at` is when the run read the value.

A completed wait without an output timed out. A purged run lost its outputs, so then only the times can tell: a wait that ended before its timeout was resumed, and otherwise the state is `unknown`.

The wait's entry says the same in `endedBy`: `resumed`, `timedOut`, `notYet` while it is pending, or `unavailable` when the store no longer says. `timedOut`, the field of Spinto 0.1, has a value only when `endedBy` does, and is absent otherwise.

A pending wait is `waiting` only when Spinto read that its value hasn't arrived. The waits table says so for the whole run, as it does on the lists, so a run that owns more tokens than Spinto reads keeps the right activity. Without that table, and for a run read through `laravel::workflow::find`, which lists a token whether or not its value arrived, a pending wait, its `resumedAt` and the run's activity are `unknown`. The lists need the table, and fail without it.

A run that ended (completed, failed or cancelled) waits for nothing, even when its last entry is still a `pending` wait, as a cancelled run's is: its `waitingFor` is empty, and the wait is `abandoned`, with no timeout and no resume. Every entry the store still has as `pending` is `abandoned` too, in the journal, the graph and the current entry: it has no finish time and no `wakeAt`, its duration runs to the run's end, and the timeline schedules nothing for it. The stored wake or timeout time it held moves to `lapsedWakeAt`, which nothing shows as upcoming; a replay of the run before its end shows it as the entry's `wakeAt`.

<a name="the-execution-graph"></a>
### The Execution Graph

The graph shows what was observed, never a guessed future:

- `run:start` is first.
- Entries go into columns in the order the run reached them. An entry that started before every entry of the current column had finished overlapped them, so it shares the column on its own lane. In the onboarding example, `create billing profile` and `reserve subdomain` run under `try_join!` and share a column.
- Edges join every entry of a column to every entry of the next. They're `observedSequence` edges: the second column started after the first ended, which doesn't prove a data dependency.
- A journal longer than Spinto reads has a `run:unread` node right after the start, labelled with how many entries it stands for. See [Long Journals](#long-journals).
- The graph ends at `run:end` for an ended run, and at `run:frontier` for an unfinished one, whose label says what's known: "Waiting for customers.3.approval, or its timeout at ... What comes next is unknown."

<a name="payloads-and-redaction"></a>
## Payloads and Redaction

Every payload, error and attribute value passes through `PayloadPolicy` (`src/workflows/redaction.rs`):

- `SPINTO_PAYLOADS=hidden` makes every payload `redacted`. Any value other than `redacted` hides payloads, so a typo never shows more.
- A JSON key matching the denylist has its value replaced with `"[redacted]"`. A key is secret when it contains one of `password`, `passwd`, `secret`, `token`, `api_key`, `apikey`, `authorization`, `authkey`, `cookie`, `credential`, `private`, `creditcard`, `cardnumber`, `sessionid` or `sessid` (case-insensitive), when one of its words is `auth`, `oauth`, `session`, `card`, `cvv`, `cvc`, `iban` or `ssn`, when its last word is `key`, or when it contains a `SPINTO_REDACT_KEYS` substring. Words split at anything that isn't a letter and at camel-case boundaries, so `cardNumber`, `userSSN` and `cvc2` are secret while `author`, `discard` and `classname` are not. The long fragments still over-match on purpose: `tokenizer` is redacted.
- String values anywhere are checked for credentials: `Bearer` tokens, `Basic` credentials, passwords in URLs, `name=value` pairs whose name a JSON key would be secret by, provider-prefixed keys (`sk_live_`, `sk_test_`, `tok_`, `whsec_`, `ghp_`, `AKIA`, and others), JWTs, and long hex or mixed-case base64 strings. Email addresses and UUIDs are kept.
- `redactedPaths` lists the JSON pointer of each replaced value, in document order.
- Redacted JSON longer than `SPINTO_PAYLOAD_LIMIT` bytes is cut to a string and `truncated` is `true`. `bytes` is the stored size.
- Error messages get the same value checks. `firstLine` is the first non-empty line, at most 300 characters.
- Of the run's context, only the names of the `logged` values are shown. Hidden context values aren't named.
- An attribute whose name is on the denylist is shown as `"[redacted]"`. Other attribute values get the value checks.

<a name="queries"></a>
## Queries

<a name="lists"></a>
### Lists

`runs`, `failures` and `waiting` page by run ID, newest first: a page selects `id < cursor ORDER BY id DESC LIMIT per_page + 1`, and `nextCursor` is the last ID shown when there's another page. Run IDs are UUIDv7, so ID order is creation order, and the ID is the table's key, so no run is on two pages or none. A cursor that isn't a run ID is refused. `per_page` defaults to 25 and is at most 100.

| Filter | Query |
| --- | --- |
| `status` | `status = ?` (`runs` only) |
| `workflow` | `workflow = ?` |
| `attribute` (`name=value`) | `id IN (SELECT run_id FROM workflow_attributes WHERE name = ? AND value = ?)` |
| `search` | ID prefix, or workflow name substring, or attribute value substring |
| `range` | `created_at >= now - range` |

`total` counts at most 10,000 matching runs (`SELECT COUNT(*) FROM (... LIMIT 10001)`), and is `unknown` beyond that.

- `failures` lists runs whose status is `failed`, and runs with an entry whose status is `failed`.
- `waiting` lists runs whose status is `pending` or `waiting`. A waiting run whose pending entry doesn't say why is listed with activity `unknown`.

A page then reads the entries of its runs (without outputs, at most 20,000) and their attributes, in batches of 200 IDs. It reads a run's entries whole or not at all, shortest journals first. A run it didn't reach has an `unknown` current entry and tries, with the reason, and the page's `bounds` say how many runs that is.

<a name="the-overview"></a>
### The Overview

`overview(range)` returns `aggregation`, one sentence per number saying exactly what it counts. In short:

- `createdByStatus` and `workflows` count runs created in the range.
- `activeByActivity` counts every unfinished run now, whatever the range. Waiting runs are classified by their pending entry, for the newest 5,000; any beyond that count as `unknown`, and the aggregation says how many.
- `retriedSteps` counts entries with `tries > 1` reached in the range.
- `durations` measures runs that *finished* in the range: nearest-rank p50 and p95, and the maximum, over at most the 10,000 most recently finished.
- `recentFailures` and `recentRuns` are the 5 and 10 newest runs created in the range.

<a name="definitions"></a>
### Definitions

`definitions()` lists the distinct `workflow` names, at most 500, with their run counts by status, the first and last `created_at`, and the step and sleep names reached by the 20 most recent runs of each, merged in the order runs first reached them. Wait and inbox names are left out because they usually contain IDs. `bounded_definitions()` returns the same list with what a limit cut from it.

`registered` is `unsupported`. Laravel for Rust registers workflows through `inventory` with private fields, so Spinto only knows names that appear in stored runs.

<a name="indexes-and-full-scans"></a>
### Indexes and Full Scans

The workflow tables have these indexes: `workflow_runs (workflow, id)`, `(status, wake_at)`, `(finished_at)`, `unique_key`; `workflow_steps (run_id, kind, name)`; `workflow_waits (run_id)`; `workflow_resumes (run_id, token, number)`; `workflow_attributes (run_id, name)`, `(name, value)`.

Every query has a `LIMIT` or is bounded by one page's run IDs. These can still scan a whole table, because no index covers them:

| Query | Scans |
| --- | --- |
| `range` filter and the overview's `createdByStatus` and `workflows` | `workflow_runs`: there's no index on `created_at`. |
| `search` | `workflow_runs` (`workflow LIKE '%...%'`) and `workflow_attributes` (`value LIKE '%...%'`). |
| `failures` | `workflow_steps`: there's no index on `status`. |
| overview `retriedSteps` | `workflow_steps`: there's no index on `tries` or `started_at`. |
| `definitions` | `workflow_runs`, for each workflow's first and last `created_at`. |

On a large store, an index on `workflow_runs (created_at)` and `workflow_steps (status)` covers most of these. Add them in the application's own migration; Spinto doesn't change the schema.

<a name="limits"></a>
## Limits

Spinto reads a bounded amount, however large the store is. When a limit leaves something out, the record says so in a `ReadBound`, and the pages, the reports and the MCP text show it in words:

```json
{
    "id": "journal",
    "label": "Journal entries",
    "completeness": "partial",
    "limit": 2000,
    "returned": 2000,
    "total": { "state": "value", "value": 100000 },
    "nextCursor": "v1.OTgwMDE",
    "window": "the newest entries",
    "reason": "Spinto reads a run's newest 2000 entries. 98000 earlier entries weren't read."
}
```

Spinto asks for one row more than the limit, so a list that holds exactly as many rows as the limit is `complete`. `total` is a number only when Spinto counted. A run keeps its bounds in `facts.evidence.bounds`, complete ones included. Pages, the overview, the job history, the workers and the throughput have `bounds` only when a limit cut them.

<a name="long-journals"></a>
### Long Journals

Spinto reads the newest 2,000 entries of a run's journal. The newest ones say where the run is and how it ended, and reading one stretch leaves one hole, at the start, instead of one in the middle:

- The graph goes from `run:start` to `run:unread`, then to the entries that were read. It still ends at `run:end` or `run:frontier`, because the run's own row says whether it ended. The label there adds that the graph shows the newest entries only, unless it names a try Spinto saw start.
- The timeline has a `gap` event where the unread entries belong, and the page draws no "nothing recorded" stretch: an unread entry may have been running.
- Where the run stands comes from its whole journal when it has at most 20,000 entries: Spinto reads the earlier ones' names, statuses and times, without their outputs and errors. The run's summary, its activity and the tokens in `waitingFor` are then the same as on the lists, which read 20,000 entries for a page.
- In a longer journal they come from the newest entries. When the pending entry could be one that wasn't read, they're `unknown`, and `waitingFor` has a bound of its own.
- Each entry keeps its place in the whole journal as its `index`.
- `runtime-agreement` is `blocked`: `laravel::workflow::find` returns a whole journal at once, so Spinto doesn't call it for a cut one.
- A [declared behavior](../checks.md) has no result on part of the journal. Its check is `blocked`, whether the entries that were read pass it, fail it or don't show it.
- Each section of a report says how many entries weren't read, since any of them can be the only one in the report.

Page through the earlier entries with `journal`, newest first:

```rust
let page = reader.journal(&run_id, Some(&cursor), Some(100)).await?;
```

The first cursor is the `nextCursor` of the run's `journal` bound. Agents pass the same cursor to `inspect_workflow_run` as `journal_cursor`.

<a name="every-limit"></a>
### Every Limit

| What | Limit | When it cuts |
| --- | --- | --- |
| A run's journal | 2,000 entries, the newest | `journal` bound, `readLimit` gap, `journal-limit` check, `run:unread` |
| The entries that say where a run stands | 20,000 | Current entry and activity `unknown`; `waitingFor` bound, `readLimit` gap |
| A run's tokens, and its resumed values | 2,000 each, in token order | `waits` and `resumes` bounds, `readLimit` gap. A finished run's `waits` bound says the store deleted its tokens |
| Observations of a run, and of the jobs that advanced it | 5,000, and 5,000 for each 200 jobs, the newest | `observations` and `jobObservations` bounds, `readLimit` gap, `observations` check `blocked` |
| Entries of the runs on a page | 20,000 | `pageEntries` bound, or `recentRuns` and `recentFailures` on the overview; the runs it didn't reach have an `unknown` current entry |
| Runs on a page | `per_page`, 1 to 100 | `nextCursor` |
| A list's total | 10,000 | `total` is `unknown` |
| Label values a search reads | 500 | `searchedValues` bound; `total` is `unknown` |
| Overview: waiting runs classified | 5,000, the newest | `waitingRuns` bound; the rest count as `unknown` |
| Overview: pending entries of those runs | 20,000 | `waitingEntries` bound |
| Overview: workflows by status | 1,000 groups | `workflows` bound |
| Durations, of runs and of jobs | 10,000, the newest | `durations` bound. `durations.count` is then the sample's size, and the overview says so |
| Definitions: workflows | 500, by name | `workflows` bound. The lists' workflow filter offers the same 500, and the URL takes any name |
| Definitions: runs read for observed entries | 20 of each workflow, 20,000 entries | Stated on the page; `workflowEntries` bound |
| Job attempts on a page | `per_page`, 1 to 100 | `nextCursor`, or a `jobAttempts` bound when the connection can't send the cursor's time |
| Observations of a page's jobs, and of one job | 5,000 for each 200 jobs | `observations` bound |
| Jobs by name | 1,000 names, with the most attempts | `jobNames` bound, on the Traces page's job filter too. A name that is listed has all of its attempts, and the totals count every attempt |
| Queue workers | 500, seen last | `workers` bound |
| A batch's members | 1,000, by job ID | `member-limit` check; the counts by status cover every member |
| Failed jobs and batches on a page, and their totals | 1 to 100, and 10,000 | `nextCursor`; `total` is `unknown` |
| Verification | The newest 25 finished runs of each workflow | Stated on the page |
| Reports | 25 to 1,000 rows, 100 by default | The report says when more match |
| MCP `resources/list` | 20 runs a page | `nextCursor` |
| MCP `search_workflows` | 500 run summaries, 25 journals, 50 matches | `complete`, `scanned`, `truncated` and `bounds` |
| A payload | `SPINTO_PAYLOAD_LIMIT` | `truncated`, with the stored size |
| An error's `firstLine` | 300 characters | `message` has the rest |

Some limits can't hide a record, so they have no bound:

- The overview, the definitions and a batch count rows by status, up to 1,000, 10,000 and 100 groups. The runtime has six run statuses and four for a batch's members, so a full group list means rows it didn't write. The definitions then have a `workflowStatuses` bound.
- The pages shorten what they show in place, never what they hold. An error on hover stops at 600 characters, with an ellipsis. A definition shows five step names, and the rest on hover. An ID is shortened to its ends, and copies whole.
- A list of IDs is read in batches of 200. Every batch is read.
- A list page's URL carries the cursors of the 20 pages before it, so it stays short enough for any server. Further back, "Newest" starts over.

<a name="the-facts-of-a-run"></a>
## The Facts of a Run

`RunDetail.facts` holds six facts. None stands in for another, so a run can be completed, agree with the runtime, and still have records missing. Missing evidence does reach the others it limits: observations past their limit make `observation` `partial`, and missing records block `behavior`.

| Fact | What it says |
| --- | --- |
| `execution` | The run's status and activity, from the store. |
| `evidence` | Whether Spinto holds everything it asked for, with each `gap` and `bound`. |
| `observation` | What [Spinto's observer](../observations.md) covered of the run. |
| `reconciliation` | Whether the records agree with `laravel::workflow::find`. Agreement isn't completeness. |
| `snapshot` | Whether the records were read at one moment. The database store's are read one after another, so it is `interval`, with both times and the names of the reads that happened. |
| `behavior` | How the declared behaviors did together. It is `notRun` when none is declared, and when the read doesn't evaluate them, and `detail` says which. |

A table Spinto couldn't read is an `unreadable` gap, never an empty list. The application's log has the cause.

A run detail that Spinto 0.1 wrote has no facts. It still loads, and each fact is `unknown` or `notRun`, with that as the reason.

<a name="evidence-checks"></a>
## Evidence Checks

`run(id)` adds checks to `RunDetail.evidence`:

| `id` | Outcome |
| --- | --- |
| `runtime-agreement` | `pass` when `laravel::workflow::find` returns the same status, entry count, and per-entry kind, name, status and tries as the rows; `fail` with each difference otherwise. An unfinished run that differs is read once more, since it may have advanced between the reads. `notRun` for stores read through the runtime API, and `blocked` when the journal was cut. |
| `schema` | The same check as `capabilities().schema`. |
| `purged` | For runs started with `purge_when_finished`: `pass` when the store deleted the input, context, output, error, and entries' outputs and errors; `fail` naming what remains. `notRun` while the run is unfinished. |
| `journal-limit` | `blocked` when the run has more than 2,000 entries, so only the newest 2,000 are shown. Absent otherwise. |

<a name="provenance"></a>
## Provenance

Every run, entry and wait carries `provenance`: `source`, `store`, `connection`, `table`, `key` (`id=...` for a run, `run_id=..., kind=..., name=...` for an entry) and `readAt`.

<a name="tests-and-fixtures"></a>
## Tests and Fixtures

| Test | What it proves |
| --- | --- |
| `tests/reader_derive.rs` | Derivations, against rows a real worker wrote while waiting, retrying, being killed mid-step, and finishing. |
| `tests/reader_redaction.rs` | The payload policy. |
| `tests/read_bounds.rs` | The limits in [Every Limit](#every-limit) that cut a list or a count, at the limit and one above it, a journal of 100,000 entries, a missing table, and the same limits through the MCP tools. Rows the test wrote, on SQLite. |
| `tests/reader_sqlite.rs` | The reader on the framework's database store on SQLite, with runs advanced by `RunsWorkflows`; a missing schema; a memory store. |
| `tests/reader_postgres.rs` | The reader against runs the example's real `queue:work` process ran on PostgreSQL, compared with `workflow:show --json`. Ignored by default. |
| `tests/reader_fixtures.rs` | Each fixture still deserializes into the contracts and serializes back unchanged. The run detail that shipped with Spinto 0.1.0, kept as it was in `tests/fixtures/0.1.0`, still loads. |

The fixtures in `tests/fixtures/*.json` are written by `reader_postgres` from real runs:

```shell
cargo build
SPINTO_READER_DATABASE_URL=postgres://127.0.0.1/spinto_reader SPINTO_WRITE_FIXTURES=1 \
    cargo test --test reader_postgres -- --ignored --nocapture
```

Fixtures prove the frontend's presentation only. Runtime compatibility is proven by `reader_sqlite` and `reader_postgres`.
