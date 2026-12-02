# SPEC — Spinto

## Purpose
A developer running a Laravel for Rust application installs Spinto to see what the application's durable workflows and queued jobs did, are doing, are waiting for, failed at and recovered from, with the evidence for each conclusion.

## Requirements

E = essential (needed even on an infinitely fast machine). A = accidental (a technology or speed choice, quoted from the owner where demanded).

### Access
| ID | E/A | Requirement |
|----|-----|-------------|
| R1 | E | When a visitor the host application hasn't authorized opens any Spinto page or tool, the system refuses and shows no run or job data. |
| R2 | E | When any value that looks like a credential would be shown, the system shows it replaced and says which path was replaced and why. |
| R3 | E | When a value the runtime marks hidden exists, the system shows neither the value nor its name. |

### Workflows
| ID | E/A | Requirement |
|----|-----|-------------|
| R10 | E | When a developer lists workflow runs, the system shows each run's workflow, status, current entry, tries, start, last activity and duration, filterable by status, workflow, attribute and time range. |
| R11 | E | When a developer opens a run, the system shows the steps, sleeps and waits the runtime recorded, in the order they were first reached, with which ones overlapped in time. |
| R12 | E | When a run hasn't finished, the system shows that its next step is unknown instead of guessing it. |
| R13 | E | When a developer selects an entry, the system shows its status, tries, times, redacted output and last error, and the same entry is selected in every view of the run. |
| R14 | E | When the runtime didn't record something (earlier tries' errors, a try interrupted by a crashed worker, a running step), the system says it wasn't recorded instead of showing nothing or zero. |
| R15 | E | When a run is waiting, the system shows what it waits for and when it is scheduled to wake or time out, marked as scheduled. |
| R16 | E | When a developer lists workflows, the system shows each workflow name with its run counts by status and the step names observed in its runs. |
| R17 | E | When a run's state changes while its page is open, the page shows the new state within the configured refresh interval and marks itself stale when it can't refresh. |
| R18 | E | When a step's try or a run's ending happens after Spinto was installed, the system later shows it in the run's history with its time, outcome and error, even after the runtime has overwritten the entry. |
| R19 | E | When a run's history has gaps (before installation, or a try the observer missed), the system shows the gap instead of joining across it. |

### Queues and jobs
| ID | E/A | Requirement |
|----|-----|-------------|
| R20 | E | When a developer opens the queues page, the system shows each configured queue connection with its current pending, delayed and reserved counts and the age of its oldest pending job, marked approximate where the driver estimates them, and "not reported by this driver" where it can't. |
| R21 | E | When a developer lists failed jobs, the system shows each failed job's name, queue, failure time and redacted first error line, or a link to where the hosting platform keeps them. |
| R22 | E | When a developer opens a batch, the system shows its total, pending, failed and processed job counts and its state. |
| R23 | E | When a job attempt finishes after Spinto was installed, the system later shows that attempt in the job history with its outcome and duration. |
| R24 | E | When a developer asks for throughput or duration over a time window, the system computes it from recorded attempts and states the window and what was counted. |
| R25 | E | When a job advanced a workflow run, the system links the job attempt and the run in both directions. |
| R26 | E | When a queue worker process runs on a host Spinto is installed in, the system shows it with its connection, queues, start time and when it was last seen, and marks it as not seen once it misses its expected check-ins. On Laravel Cloud's managed queues it also links to Cloud's worker chart. |

### Correlation and traces
| ID | E/A | Requirement |
|----|-----|-------------|
| R30 | E | When a run entry, job attempt or request carries a trace identifier, the system shows it and links to the configured trace viewer. |
| R31 | E | When no trace identifier or trace viewer exists, the system says tracing isn't configured instead of showing an empty trace. |
| R32 | E | When the system observed a run's job attempts, workflow advances and step tries, it shows them nested (job attempt, then advance, then step try) with their timings and failures, and links to the trace viewer for the spans inside them. |

### Verification
| ID | E/A | Requirement |
|----|-----|-------------|
| R40 | E | When the host application declares an expected behavior for a workflow, the system evaluates it against each run and shows pass, fail, blocked or not run, separately from the run's own status. |
| R41 | E | When a check fails, the system shows the expected and the observed values and the records it compared. |
| R42 | E | When a developer looks at a workflow's expected behaviors across runs, the system shows each run's outcome for each behavior, and a run with no result for a behavior shows as not checked. |

### Environment
| ID | E/A | Requirement |
|----|-----|-------------|
| R50 | E | When a developer opens the environment page, the system shows which capabilities this deployment supports (listing runs, step outputs, queue sizes, job history, tracing, hosting-platform integration) and why each unsupported one is unsupported. |
| R51 | E | When the application runs on Laravel Cloud, the system links to Cloud's own pages for what Cloud manages (failed managed-queue jobs, logs, workers) instead of duplicating them. |

### Agents
| ID | E/A | Requirement |
|----|-----|-------------|
| R60 | E | When an authorized agent asks for runs, a run, an entry, failures, waiting runs, workflows, capabilities or a search, it gets the same records the pages show, with the same redaction. |
| R61 | A | The agent interface speaks the Model Context Protocol, over a local command and over token-protected HTTP (owner: "an exposed mcp … pretty core"). |

### Reports and exports
| ID | E/A | Requirement |
|----|-----|-------------|
| R80 | E | When a developer exports a report (one run, a filtered list of runs, failures or waiting runs, queues with their failed jobs and batches, or the environment), the system gives the same records the page shows, with the same filters and the same redaction, as JSON and as a printable document. |
| R81 | E | When a developer exports, they choose which sections the report includes and which filters apply, and the report states those filters, when its records were read, and which sections were left out. |
| R82 | E | When a developer exports a visualization (a run's workflow graph, its execution timeline, or its attempt tree), the system gives it as an image file, and the printable report includes it. |
| R83 | A | The printable document is a print-styled page in the dashboard's own design, on US Letter paper, which the browser saves as PDF (owner, 2 Dec: "the pdfs should use the designs from ui but be beautiful and letter sized"). |

### Visualizations
| ID | E/A | Requirement |
|----|-----|-------------|
| R90 | E | When a developer replays a run on its page, the system shows the run's graph and its entries' times as they stood at a chosen moment, holding only what was known then, and moves only between the run's creation, the times on its timeline (from the store and from Spinto's observer) and the time the store was read, with the playback speed on screen. |
| R91 | A | Views are SVG and HTML drawn by Spinto's own components, with no charting or animation library, and motion follows the reader's reduced-motion setting (owner, 2 Dec: "use as few dependencies as possible for this and keep them consistent and beautiful"). |

### Evidence
| ID | E/A | Requirement |
|----|-----|-------------|
| R100 | E | When a developer or an agent reads a run, the system shows these as separate facts, none standing in for another: what the runtime says about the run, whether Spinto holds everything it was asked to show, what Spinto's observer covered, whether the records agree with the runtime, whether they were read at one moment, and whether the declared behaviors held. |
| R101 | E | When a developer or an agent pages through a list, the system shows every record that was in it at the start, and wasn't deleted since, exactly once and in one order, however many records share a time. |
| R102 | E | When a limit, a sample or a budget leaves part of a run, a list or a count out, the system says so wherever it shows the rest, in a record and in words: a page, a partial reload, an MCP tool, a JSON report and a printed one. |
| R103 | E | When a journal is longer than Spinto reads, the system shows its newest entries, marks where the others belong, says where the run stands from its whole journal or that it can't, and offers a cursor to page through the others. |

### Queue drivers that don't answer
| ID | E/A | Requirement |
|----|-----|-------------|
| R120 | E | When a queue driver is slow, down or broken, the system still answers within one deadline that doesn't depend on how many drivers are, and says for each queue whether its counts are the driver's answer now, an earlier one with its time, or missing and why. |
| R121 | E | When a developer or an agent reads the environment, the system asks no queue driver. |
| R122 | E | When one of Spinto's own tables lacks a column this version reads, the system names the column and shows no job history or workers from it, rather than calling the table complete or empty. |
| R123 | E | When an application is rolled back to the release before, on the same database, the system keeps recording and showing the records of both versions. |
| R124 | A | When the frontend is built, the system writes the license of every third-party package in it beside it, and fails when one is missing. |

### Technology the owner chose
| ID | E/A | Requirement |
|----|-----|-------------|
| R70 | A | Spinto installs as one Laravel for Rust package with one service provider. |
| R71 | A | Pages use Inertia, React, TypeScript, Tailwind, and Spinto's own MIT components on Base UI. |
| R72 | A | Administration pages follow Filament's panel, resource, table, filter and action conventions, ready to move onto official Filament for Rust when it ships. |
| R73 | A | Pages read correctly at 390, 768 and 1280 pixels, in light and dark, by keyboard. |

## Out of scope (for the first release)
- Starting, supervising, scaling or balancing queue workers. The runtime and Laravel Cloud do this.
- Storing traces or logs. The configured trace backend and Laravel Cloud's logs keep them. Spinto keeps only the boundaries of job attempts, advances and step tries (R32).
- Retry, cancel, resume, pause, restart or clear from the dashboard (owner decision, 2 Dec: the first release is read-only and actions come next). The commands exist; the dashboard shows the exact command. When actions ship they call the native operation, never a shell or a direct write, and each one is recorded (ActionRecord in STATE.md).
- Job history from before Spinto was installed.
- Guessing future workflow steps, progress percentages or declared workflow graphs.
- Any model or AI service.
- PDF files made by Spinto itself, and exports from a command line or MCP. The browser makes the PDF (R83); agents already get the same JSON from the MCP tools.
- Horizon-style metric snapshots, tags, monitored tags, silencing and long-wait alerts. Each is new stored state; each waits until someone needs it.
- Listing pending jobs. Only the database driver can list them; the counts in R20 come first.

## Assumptions
- "Queue depth over time" starts as the current depth only. A depth history needs periodic sampling, which is new stored state; it waits until someone needs the history.
- The runtime has no worker registry, and reservation renewal proves only that some process holds a job. Spinto's own check-in from each worker process (R26) is the only worker list on self-hosted deployments, and it is labelled as Spinto's observation.
- Expected behaviors are declared in the host application's code, not stored by Spinto.
- The first release covers workflows completely (R1–R19, R50, R60–R61), queues to the extent the runtime already records them (R20–R22), and expected behaviors (R40–R41), because the launch demo shows a run that completed while one of its checks failed. R23–R26 and R30–R32 follow; the capability audit (2 Dec) confirmed public signals feed all of them: job events, a `tracing` layer and a worker tick, all registered from Spinto's provider, none replacing the host's exporter.
- Job history has blind spots the runtime creates, shown as such: jobs on the `sync` connection, payloads a worker can't decode, and the error text of attempts that will be retried. A failed workflow run settles its advance job, so queues (and Laravel Cloud) count that job as processed; Spinto shows the run's failure from the workflow store.
- Trace identifiers exist only when the host exports traces. Without an exporter Spinto still nests the boundaries it observed in one worker process, and says tracing isn't configured (R31).
- Workflows that are registered but have never run aren't listed (R16): the runtime keeps its registry private. An upstream proposal asks for the names.
- Filament for Rust isn't installable yet (1 Dec: an announcement and an empty placeholder crate), so R72 stays a convention.
- Wait tokens are shown after the same credential redaction as payloads. Signed resume and webhook URLs are never read or shown.
- A replay moves between the times the store records: when each entry was reached and when it finished. The times of earlier tries come only from Observation (R18); until a run has them, a replay shows a step as running from its first reach to its finish.

## Vocabulary
- run: one execution of a durable workflow, as the runtime stores it.
- entry: one step, sleep, wait or inbox record in a run's journal.
- try: one attempt at a step; the runtime keeps only the count and the last error.
- job attempt: one execution of a queued job by a worker.
- batch: a group of queued jobs the runtime tracks together.
- queue: a named list of pending jobs on a connection in the host application.
- trace identifier: the OpenTelemetry trace id the runtime attaches to spans and log lines.
- capability: something this deployment's runtime, driver or platform can report.
- expected behavior: a host-declared rule about a run, such as "approval comes before provisioning".
- scheduled: a future time the runtime has set, which has not happened yet.
- view: a drawing of records Spinto has already read, such as a run's graph, its timeline or its attempt tree. A view stores nothing.
- replay: a run shown as it stood at a chosen recorded moment.
- completeness: whether something holds everything it was asked for: complete, partial (something is known to be missing) or unknown.
- bound: a limit, sample or budget on one read, with what it left out.
- observer: Spinto's recorder in one process, for one lifetime of that process.
