# Recovery verification

Spinto claims to show what the workflow runtime recorded when a worker died, a queue lost a job, or a run sat waiting with nobody to advance it. These scripts make those things happen to real runs, with real queue workers and a real Postgres store, and keep a snapshot of the rows at every stage, so the claim can be checked against evidence rather than taken on trust.

Laravel for Rust workflows run their steps **at least once**. A step that a worker was running when it died runs again, so its side effect can happen twice. Nothing here shows exactly-once execution, and Spinto never claims it.

- [Running the scripts](#running)
- [The scenarios](#scenarios)
- [Evidence and verdicts](#evidence)
- [What the runs showed](#results)
- [What this means for Spinto](#for-spinto)

<a name="running"></a>
## Running the scripts

The scripts drive the example application in `examples/onboarding`. Migrate its database first; the scripts read `DATABASE_URL` from the environment, or from the example's `.env`:

```shell
cd examples/onboarding && cargo run -- migrate && cd ../..

scripts/verify/worker-interruption.sh /path/to/evidence/worker-interruption
scripts/verify/recovery-suite.sh /path/to/evidence/recovery-suite
scripts/verify/recovery-suite.sh /path/to/evidence/recovery-suite stranded-recovered   # one scenario
```

Keep the evidence directory outside the repository. Each script builds the example with `cargo build`, or uses `SPINTO_VERIFY_BIN` if you set it, and records the binary's hash, the commit, and the database it ran against. Every wait has a time limit, and every worker a script starts is stopped when it exits, even after a failure or `Ctrl-C`. A run of the whole suite takes about three minutes, most of it the minute a killed worker's job takes to be reclaimed.

The scripts change the example's database only through the application: `demo:start`, `demo:approve`, `demo:reinstate`, `workflow:recover`, `workflow:retry`, and the workers. The one exception is the stranded-run scenario, which deletes the run's rows from the `jobs` table to stand in for a lost queue.

<a name="scenarios"></a>
## The scenarios

`worker-interruption.sh` runs one long scenario: a run that fails provisioning twice on purpose, then has its worker killed with `SIGKILL` while it builds the welcome pack. `recovery-suite.sh` runs five shorter ones:

| Scenario | What happens | What must be true |
| --- | --- | --- |
| `killed-mid-step` | A worker is killed with `SIGKILL` 2 seconds into a 20-second step. A second worker is started at once | The step wasn't recorded as finished. The second worker runs it again, from the start, and the run completes. The step's side effect ran more times than the store's `tries` for it. The steps before and after it ran once |
| `stopped-during-sleep` | The worker is stopped with `SIGTERM` while the run sleeps for 15 seconds. A worker is started again 5 seconds after the sleep ended | Nothing advanced the run while no worker ran; its wake-up job was due and still queued. The new worker completes the run, and the step after the sleep runs once |
| `stranded-recovered` | While the run sleeps, its queued jobs are deleted. A worker keeps running past the sleep's end | The run stays `waiting`: a worker can't advance a run it has no job for. `workflow:recover` wakes it, and it completes with the step after the sleep run once |
| `approved-offline` | The worker is stopped while the run waits for approval, and the approval is delivered with no worker running | The run doesn't advance, and the approval is a due job in the queue. A new worker processes it, provisioning runs once, and the run completes |
| `retried-after-fatal` | The customer is suspended, so provisioning fails with `workflow::fatal`. The customer is reinstated and the run retried with `workflow:retry` | The fatal error wasn't retried, and the step is out of tries. After `workflow:retry` only the failed step runs again; the steps before it keep their recorded results. The run completes |

<a name="evidence"></a>
## Evidence and verdicts

Each scenario writes a directory named after it:

| File | Contents |
| --- | --- |
| `NN-<stage>.jsonl` | The run's row, its steps, its queued jobs and its side effects, as JSON lines, taken at that stage |
| `checks.txt` | Each expectation, `ok` or `FAIL`, and the side-effect and `tries` counts |
| `verdict.txt` | One line: `VERDICT <scenario> PASS|FAIL run=<id> reader=<match|mismatch|blocked>` |
| `workflow-show.txt`, `workflow-show.json` | The runtime's own view of the finished run |
| `side-effects.txt` | Every execution of every step's external work, with its attempt number |
| `reader.json`, `reader-compare.txt` | What Spinto's reader makes of the run, and whether it agrees with the rows |
| `worker-*.log`, `commands.log` | The workers' and commands' output |

The evidence directory also gets `timeline.log`, every event with a UTC timestamp, and `verdicts.txt`, every verdict line followed by `SUITE PASS n/n` or `SUITE FAIL n/n`. The script exits non-zero when any scenario fails.

The reader comparison runs `demo:reader <run>`, which prints `Reader::run` as `spinto.v1` JSON, and checks the run's status and every entry's status and tries against the rows. A mismatch fails the scenario. While the reader can't read yet, the comparison is recorded as `blocked` and doesn't fail it.

<a name="results"></a>
## What the runs showed

The first full runs, on Postgres with the database queue, passed every scenario: `SUITE PASS 5/5`, and `worker-interruption` `PASS`. The reader comparison was `blocked`, because the reader wasn't built yet. What the rows showed:

- **A killed step leaves no row.** Right after the `SIGKILL`, the run was `running` with `leased_until` about a minute ahead, and the step being run had no row in `workflow_steps` at all. The queue job was reserved with one attempt. Nothing in the store said a step was in progress, or which one.
- **The rerun hides the first execution.** About 60 seconds later the second worker reclaimed the job and ran the step from the start. Both executions saw attempt `1`, and the finished step's row has `tries = 1` and the rerun's `started_at`. The side-effect table has two rows for the step. The store has one.
- **A sleep with no worker just waits.** The run stayed `waiting` past its wake time with its wake-up job due, and completed within a second of a worker starting.
- **A lost wake-up strands a run silently.** With its jobs deleted, the run stayed `waiting`, with a `wake_at` in the past, while a healthy worker ran. `workflow:recover` reported `1 workflow run woken.` and the run completed. The example schedules `workflow:recover` every five minutes, so in a running application a stranded run waits at most that long.
- **A resume is a queued job.** An approval delivered with no worker running was stored, and queued as a due job. The run advanced only when a worker started.
- **`workflow:retry` reruns from the failed step.** The steps before it kept their results and didn't run again.
- **A run's `wake_at` isn't always its next wake-up.** After the approval, while the run was `running`, its row still held the approval wait's seven-day timeout. The timeout's job stays queued until it fires and finds the run gone past it.

<a name="for-spinto"></a>
## What this means for Spinto

- Spinto must not present `tries` as the number of times a step ran. It is the number of tries the runtime recorded, and a killed worker's try isn't recorded.
- A `running` run whose `leased_until` has passed has a worker that died or stalled. Spinto can say so, and say that the step it was running will start again from the beginning when the job is reclaimed. It can't say which step that is until the step finishes.
- A `waiting` run whose `wake_at` has passed with no due job is stranded until `workflow:recover` runs. From the workflow tables alone, Spinto can show the overdue `wake_at` but not whether the job is lost or just late. Only with the database queue could it check the `jobs` table for the run's job.
- `wake_at` means the next wake-up only while a run is `waiting` or `pending`.
