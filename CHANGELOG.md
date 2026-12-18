# Changelog

## 0.2.0

- Spinto now builds on `laravel-rust` 0.4, checked against 0.4.0. An application on `laravel-rust` 0.1 keeps using Spinto 0.1. The workflow and queue tables kept every column Spinto reads.
- Spinto's migrations take `&mut Transaction<'_>`, and the reader opens a `db::Connection`, as 0.3 and later name them. Spinto declares its migrations at module level, as 0.2 and later require.
- The batch agreement check compares a copy of what `laravel::queue::find_batch` returns (`RuntimeBatch`), because 0.4 keeps `Batch`'s constructor for the framework. What the check reports is unchanged.
- `laravel-rust` 0.4 builds its TLS with `aws-lc-sys` instead of the `sqlx` stack.

## 0.1.0 (2026-12-02)

The first release. Spinto is read-only: it shows the command for every action instead of running it.

### Workflow runs

- Run lists (all runs, failures and waiting runs), filterable by status, workflow, attribute, time range and search. Each run shows its current entry, tries, start, last activity and duration.
- The run page draws the steps, sleeps and waits the runtime recorded in three views: a graph, an execution timeline and an inspector. Selecting an entry in one selects it in the others.
- The inspector shows each entry's tries, times, redacted output and last error, and the source of every value.
- A waiting run shows what it waits for and when it is scheduled to wake or time out. A run that ended while an entry was still pending shows that entry as abandoned, with no scheduled time.
- Stalled runs get their own states: overdue, resumed but waiting for a worker, and lease lapsed. Each one gives the `workflow:recover` command.
- Replay a run on its page: step back and forward through the moments the store recorded, or play them at ×1, ×4, ×16 or ×60. The graph and timeline show the run as it stood at that moment, and selection stays in step with the inspector. Play is off when the system asks for reduced motion.
- Open pages re-read the store every `SPINTO_POLL_SECONDS`, and mark themselves stale when they can't.
- The definitions page lists each workflow with its run counts by status and the step names seen in its runs.

### Queues

- Each queue connection's pending, delayed and reserved counts and the age of its oldest pending job, marked approximate where the driver estimates.
- Failed jobs with their redacted payloads and first error line. On Laravel Cloud's managed queues, a link to where Cloud keeps them.
- Batches with their jobs, and their total, pending, failed and processed counts.

### Observations

The runtime overwrites a step's row on every try and keeps no job history, so Spinto records these itself through the runtime's public events and spans, into two tables of its own:

- Every job attempt, workflow advance and step try, including a try a killed worker cut short. Run pages merge these into the run's history and show gaps rather than joining across them.
- The job page lists a job's attempts, its final error and the runs it advanced.
- Each run's attempt tree (job attempt, then advance, then step try) as a waterfall.
- The workers page lists the `queue:work` processes that are checking in, and marks a worker not seen after two missed check-ins.
- The traces page lists recent job attempts with links to your trace viewer (`SPINTO_TRACE_URL`), or says tracing isn't configured.
- Recording never blocks a job: observations go through a bounded buffer that drops and counts when full. `spinto:prune` keeps `SPINTO_RETENTION_DAYS` (default 7).

### Expected behaviors

- Declare checks with `.expect(..)`, such as "the welcome pack builds within 10 seconds". Each run shows pass, fail, blocked or not run beside its status, and a check never changes the status.
- A failing check shows the expected value, the observed value and the records it compared.
- The verification page shows each behavior's results across a workflow's 25 newest finished runs. A run with no result for a behavior reads "not checked".

### Environment and Laravel Cloud

- The environment page lists what this store, these queue drivers and this platform can report, and why anything missing is missing.
- With `SPINTO_CLOUD_URL` set, Spinto links to Cloud's own pages for what Cloud manages: managed queues' failed jobs, logs and workers.

### Exports

- Export a run, a list of runs, failures or waiting runs, the queues with their failed jobs and batches, or the environment, as JSON or as a printable report. Pick the sections and the filters in the Export dialog.
- JSON exports hold the same records the page shows, with the same access check and redaction. Each one states its filters, when it was read, and which sections were left out. Payloads stay out unless you include them and `SPINTO_PAYLOADS` allows them.
- Printable reports use the dashboard's design on US Letter paper, without the dashboard's command hints. Run and environment reports print portrait, and list reports print landscape. Each page is numbered, and tables break cleanly across pages. The browser saves the report as a PDF.
- The workflow graph, the execution timeline and the attempt tree each download as SVG or PNG, drawn from the same layout as the screen. The graph also downloads laid out top to bottom.
- The printed run report draws the graph top to bottom, so it fits a Letter page at a readable size, along with the timeline and the attempt tree. Reports print white whatever the system's theme.

### MCP server

- 16 read-only tools that return the same redacted records the pages show: runs, a run, an entry, failures, waiting runs, definitions, the overview, capabilities, search, queues, failed jobs, a batch, job history, a job, workers and a run's attempts.
- Served over stdio (`spinto:mcp`) and over HTTP at `/spinto/mcp` when `SPINTO_MCP_TOKEN` is set.

### Security

- Every page, partial reload and tool is refused until the host's `Authorize` says yes.
- Credentials in payloads, errors and outputs are redacted, with the path and the reason. The runtime's hidden context never appears, not even its key names.
- A step, wait, resume or attribute whose name looks like a credential, and a JSON key or logged context key that does, is shown as `[redacted 1]`, `[redacted 2]` and so on, numbered within its run or payload, with its value hidden. The name never appears in an entry id, a URL or a reported path. Job names, batch names, and workers' hosts and queues get the same checks.
- Provider keys are recognised also when joined to other text by `_`, as in `stripe_sk_live_…`, and so are runs of 32 or more hex digits joined to other text, such as Mailgun's `key-…`, or a part of a path, as in `trace/…`, where the path's other parts stay. A URL's password is redacted with or without a user name, as in `redis://:password@host`, while a URL path containing `@`, such as `localhost:5173/@vite/client`, reads unchanged.
- Text pairs such as `password=…`, `Authorization: Token …`, `Cookie: …` and JSON-escaped `{\"password\":\"…\"}` are secret by the same rule as JSON keys. A quoted value, single or double, is hidden up to its real closing quote, past escaped quotes and backslashes. Redaction takes time in proportion to the text, so no stored value can stall a page.
- Search and filters match only what the pages show. A secret attribute name, or a value that would be redacted, matches nothing, so the result count can't confirm a guess.
- Spinto never writes to the runtime's tables.
- Every Spinto page carries a strict Content Security Policy with a per-request nonce. The MCP endpoint's responses carry the same private headers.

### Not in this release

- Retry, cancel, resume, pause and restart from the dashboard. Each page shows the exact command instead.
- Starting or supervising workers. See [Deployment](docs/deployment.md) for systemd and Laravel Cloud.
- Storing traces or logs, metric snapshots, tags and alerts, and listing pending jobs.
- Comparing two runs, a workflow's observed shape across its runs, and charts of runs by status or failures by cause.

### Known limits

- A worker killed mid-job fires no job event, so that attempt's outcome shows as unknown. Spinto knows about it only from its step tries.
- A step killed within about 2 seconds of starting may leave only a gap.
- After a worker is killed, its run reads as running until the lease lapses, because tries aren't tied to worker processes.
- Search reads at most 500 distinct attribute values matching the text, so a very broad search on a large store may miss runs. Narrow the text to find them.
- The frontend bundle is about 1.1 MB, most of it React, Base UI and Inertia.
- Redaction is a backstop. `pass=` and `pwd=` aren't secret names; an unquoted value stops at `&`; a URL password holding a raw `/`, `?` or `#`, or longer than 256 characters, isn't read as one (percent-encode it); a quoted value with no closing quote has only its first word hidden; JSON escaped twice isn't read as pairs; a credential split across a JSON key and its value isn't recognised; `SPINTO_REDACT_KEYS` applies to JSON keys, not to pairs inside text. Trace IDs are shown whole, because the trace viewer link needs them.
- An expected behavior keyed on a step whose name is redacted reads "not run". Job names that look like credentials all read `[redacted]`, so they share one row in throughput and can't be filtered by name.
- The frontend's components are Spinto's own (`resources/js/kit/`), MIT like the rest of the crate, on Base UI, Heroicons and Tailwind, all MIT. Every dependency the built bundle carries can be redistributed, so the crate is publishable to crates.io. The published crate ships the built `dist/`; a build from a clone needs `npm ci && npm run build` first, and `build.rs` stops with that instruction when `dist/` is empty. SQLite is on by default, so `spinto = "0.1"` compiles on its own. PostgreSQL is opt-in. To leave SQLite out, for example on a PostgreSQL-only host, use `default-features = false, features = ["mcp", "postgres"]`.
