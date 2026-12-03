# STATE — Spinto

Spinto reads almost everything it shows. The runtime, the queue drivers, the trace backend and the hosting platform already store their records; Spinto computes its views from them on every read. Spinto stores only what nobody else keeps.

## External state (read, never written)
| source | owner | read by |
|--------|-------|---------|
| workflow runs, journal entries, waits, resumes, attributes | the workflow store (`workflow_*` tables, through config) | R10–R17, R60 |
| `workflow::find` run info | the runtime | R11 runtime-agreement check |
| queue sizes (pending, delayed, reserved, oldest pending) | the queue driver, through `QueueManager::sizes` | R20 |
| failed jobs | the `failed_jobs` table, for every connection except `cloud` | R21 |
| batches and their members | the `job_batches` and `job_batch_jobs` tables, through `find_batch` for one batch | R22 |
| managed-queue failures, queue charts, logs, workers | Laravel Cloud | R21, R26, R51 (linked, not read) |
| spans below a step try | the configured trace backend | R30, R32 (linked, not read) |
| configuration (store, connections, drivers, trace exporter, `SPINTO_*`) | the host application | R50 |

## Essential relations (stored by Spinto)

### Observation (from R14, R18, R23, R25 and R32)
| field | type | notes |
|-------|------|-------|
| kind | text | key; `job-attempt`, `job-failed`, `advance`, `step-started`, `step-try` or `run-ended` |
| subject | text | key; `connection:job_id` for `job-attempt` and `job-failed`, the run id otherwise |
| part | text | key; the entry id (`step:name`) for `step-started` and `step-try`, empty otherwise |
| attempt | integer | key; the job attempt for `job-attempt` and `job-failed`, `workflow.attempt` for `step-started` and `step-try`, 0 otherwise |
| at | timestamp | key; when the native signal fired |
| job | text, nullable | `connection:job_id` of the job attempt an `advance`, `step-started` or `step-try` ran inside |
| job_attempt | integer, nullable | that job attempt's number |
| name | text | the job's registered name or the workflow name |
| outcome | text, nullable | as the native signal reports it |
| duration_ms | integer, nullable | when the native signal reports it |
| error_line | text, nullable | first line, redacted before it is stored |
| queue | text, nullable | for `job-attempt` |
| trace_id | text, nullable | when the host exports traces |

Key: (kind, subject, part, attempt, at). `at` is in the key because the runtime doesn't count a try its worker was killed during: the rerun carries the same `workflow.attempt`, and both must be kept.

| kind | native source |
|------|---------------|
| `job-attempt` | `JobProcessed`: outcome, duration, attempt; trace id from the current OpenTelemetry context |
| `job-failed` | `JobFailed`: the error, for a job that failed for good |
| `advance` | the `workflow` span (target `laravel::workflow`) closing inside a `job` span (target `laravel::queue`), seen by Spinto's `tracing` layer |
| `step-started` | the `step` span opening, seen by the same layer |
| `step-try` | the `step` span closing; the error from the runtime's retry warning |
| `run-ended` | `RunCompleted`, `RunFailed` and `RunCancelled` |

Why it can't be computed: the runtime keeps one row per entry and overwrites it on each try, and every queue driver deletes a job when it finishes. Once overwritten or deleted, the earlier facts exist nowhere else.

### WorkerSighting (from R26)
| field | type | notes |
|-------|------|-------|
| host | text | key; the machine's hostname |
| pid | integer | key |
| started_at | timestamp | key; when the process first checked in |
| connection | text | from the runtime's worker host description |
| queues | text | the queues the process works, in order |
| last_seen_at | timestamp | the latest check-in |

Source: a tick that runs only in `queue:work` processes. Why it can't be computed: the runtime keeps no record of worker processes; an idle worker writes nothing anywhere.

### ActionRecord (only when dashboard actions ship; not in the first release)
| field | type | notes |
|-------|------|-------|
| id | integer | key |
| actor | text | the host user's identifier |
| action | text | the native command it invoked |
| target | text | run id, job id, queue or batch |
| requested_at | timestamp | |
| result | text | the command's reported outcome |

Why it can't be computed: who asked for an action exists only at the moment they ask.

## Host declarations (code, not stored)
- `Authorize`: who may see Spinto (R1).
- Expected behaviors: pure checks over a run (R40).
- Trace viewer URL template (R30).

## Derived data (computed, never stored)
| name | definition | needed by |
|------|------------|-----------|
| activity | queued, running, sleeping, overdue (a wake time passed with no advance), awaiting resume, resumed and waiting for a worker (`workflow_waits.resumed_at` set), retry scheduled, lease lapsed (running with `leased_until` passed), finished, or unknown when the entry or the token that would tell wasn't read, from run status, its pending entry and the clock | R10, R14, R15 |
| attempts | tries per entry: the last one from the entry's status and error, earlier ones from `step-try` observations, interrupted ones from a `step-started` with no `step-try` for the same job attempt once that job attempt ended, the rest marked not recorded | R13, R14, R18 |
| timeline | run created, entries reached, completed, failed, resumed, timed out, retries and wakes scheduled, run finished, ordered by time then journal order | R11, R15 |
| graph | entries in first-reached columns, overlapping entries in lanes, a start node and an end or unknown-next node | R11, R12 |
| overview counts | runs created in a window by status; unfinished runs by activity; retried entries | R10, R24 |
| durations | finished minus started per entry and run; p50, p95 and max over runs finished in a window | R10, R24 |
| definitions | distinct workflow names with counts, first and last seen, observed entry names | R16 |
| redacted payloads | stored payloads with credential paths replaced, `hidden_context` removed and size cut | R2, R3 |
| queue depth now | the driver's sizes for each configured connection and queue, given for the read or at most a second before it, or its last answer marked stale | R20, R120 |
| last driver answer | per connection and queue, in the process's memory only: when it was asked, when it answered, its last sizes, the last failure's reason and when to ask again. At most 256 of a connection besides its own queue, lost when the process stops | R120, R121 |
| batch progress | total, pending, failed and finished counts from the batch record | R22 |
| run history | Observation rows for a run merged with the derived timeline, with gaps where no observation covers a span of time | R18, R19 |
| job history | `job-attempt` and `job-failed` observations for one job, in attempt order | R23 |
| throughput and duration over a window | count and percentiles of `job-attempt` observations in the window | R24 |
| run–job links | `advance` observations joined to `job-attempt` observations on job and job attempt | R25 |
| worker liveness | seen, or not seen once now minus `last_seen_at` passes twice the check-in interval | R26 |
| attempt tree | for one run: job attempts, the advances inside them and the step tries inside those, joined on job and job attempt | R32 |
| capabilities | what the configured store, drivers, trace exporter and platform can report | R50 |
| check results | each expected behavior evaluated against a run's derived detail | R40, R41, R42 |
| runtime agreement | reader result compared with `workflow::find` | R11 |
| staleness | now minus the last successful refresh | R17 |
| report | the records one page shows for the chosen filters, cut to the chosen sections, with the filters, the read time and the omitted sections attached | R80, R81 |
| visualization image | a standalone SVG drawn from the same layout the page uses (graph columns and lanes, timeline rows, attempt tree), and a PNG rasterized from it in the browser | R82 |
| replay frame | the run as it stood at a recorded moment: the entries reached by then, each one's ending only if it came by then, the graph cut to those entries, and the timeline events at or before it, each as it read before any later record changed it (an interrupted try as started, an abandoned entry as pending with its lapsed scheduled time) | R90 |

## Constraints
- C1: Spinto never writes to any external state source.
- C2: Every shown value names its source (store table and key, runtime call, observation, or derivation).
- C3: A value a source doesn't record is shown as unsupported, unavailable or not yet, never as zero or empty.
- C4: A scheduled time is never shown as something that happened.
- C5: Hidden context names and values never leave the reader, including the `hidden_context` of job payloads.
- C6: Error text is redacted before it is stored in Observation.
- C7: Observation and WorkerSighting rows older than the configured retention are deleted; no derived value assumes history beyond retention.
- C8: A check result never changes a run's status, and a run's status never changes a check result.
- C9: Observations are only appended (and deleted by retention); a later observation never edits an earlier one. `WorkerSighting.last_seen_at` is the one field Spinto overwrites.
- C10: Wait tokens pass through credential redaction; signed resume and webhook URLs are never read.
- C11: Spinto never replaces the host's trace exporter and never reads the runtime's private cache keys.
- C12: Recording an observation never fails or noticeably slows the job that produced it.
- C13: An export never shows more than its page: it applies the same gate, redaction and payload policy, and payloads stay out unless the developer includes them and `SPINTO_PAYLOADS` allows them.
- C14: Spinto never shows more certainty than its records support. The facts about a run (R100) are separate; a successful merge isn't completeness, agreement with the runtime isn't completeness, and a loss that can't be counted is unknown, never zero.
- C15: A list is ordered by a key that is unique for its rows, and the next page starts exactly after the last row shown in that order. A cursor Spinto didn't write is refused and never repeated.
- C16: A read asks for one row more than its limit, so a cut is known. A cut never turns into an empty list, a zero, an exact-looking total, a finished-looking graph or a behavior's result, and a table that can't be read is a gap, not an empty one.
- C25: No page, report or tool waits on a queue driver longer than one deadline shared by all of them. A question past it is cancelled.
- C26: A failed or missing driver answer is never a zero. Counts from an earlier answer are shown only as stale, with their time. A zero the driver itself makes up of half an answer, as the runtime's `sqs` driver does, reads as its count.
- C27: A queue driver's own error text goes to the host's log, redacted, and nowhere else.
