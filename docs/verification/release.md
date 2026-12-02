# Release verification

One command runs every check a release of Spinto needs, on your machine, and writes down what each one did:

```shell
scripts/verify/release.sh ~/spinto-evidence
```

Name a new folder each time. The script refuses one that already holds a run, because a later run in it could hide an earlier failure.

It works on the commit that's checked out, and refuses to start with uncommitted changes, so the evidence names one commit. It never publishes, tags, pushes or deploys.

- [What it needs](#requirements)
- [Reading the summary](#summary)
- [The checks](#checks)
- [A new application](#new-application)
- [What it doesn't prove](#limits)

<a name="requirements"></a>
## What it needs

Rust, Node.js 22, Python 3, PostgreSQL's command-line tools, and a PostgreSQL server whose role can create databases. The server is `postgres://127.0.0.1` unless `POSTGRES` names another. The script creates each database it uses, and drops only those.

Playwright's browser comes from `npx playwright install chromium`, and the `laravel-new` check needs the [Laravel CLI](https://laravel.com/rust/docs/installation).

<a name="summary"></a>
## Reading the summary

`summary.json` holds the commit, the toolchain, the hashes of both lockfiles, and one entry for each check, with the exact command, how long it took and the log it wrote. `status` is one of four words:

| `status` | What it means |
| --- | --- |
| `pass` | The check ran and held |
| `fail` | The check ran and didn't hold |
| `blocked` | Something it needs is missing or didn't pass. `note` says what |
| `notRun` | You left it out with `ONLY` |

`summary.json` has one `verdict`: `pass`, `fail` or `incomplete` (nothing failed, but something was blocked or left out). Until the run ends it says `unfinished`, so a run that was killed halfway never says `pass`. A check that has more than one row counts by its worst one: nothing recorded later undoes a failure, a block or a check that wasn't run. To try again, start again in a new folder.

A check that couldn't run is never left out of the summary, and never counts as a pass. A browser test that finds nothing to look at gets a `blocked` row of its own, such as `app-left-out`. The script exits 0 when every check passed, 1 when one failed, and 2 when none failed but some didn't run.

Every check also says what its evidence is worth:

| `evidence` | What a pass proves |
| --- | --- |
| `static` | The source compiles, is formatted and packages |
| `fixture` | The code is right about recorded or synthetic records |
| `live` | A real worker, database or browser did it |

Files follow the same line: `fixture/` holds the preview's screenshots, and `live/` everything real.

While you're working on one thing, name the checks to run, with the ones they need:

```shell
ONLY="npm-ci frontend clippy" scripts/verify/release.sh ~/spinto-evidence
```

<a name="checks"></a>
## The checks

| Check | What it does |
| --- | --- |
| `gate` | The recorder's own test, `scripts/verify/checks_test.sh`: a pass can't follow a failure, and a killed run leaves no verdict |
| `toolchain` | Records the toolchain and lockfiles, and fails when the [compatibility table](../compatibility/laravel-rust.md#supported-versions) doesn't list the locked `laravel-rust` |
| `npm-ci`, `frontend`, `types`, `vitest` | Installs the locked packages, builds the frontend, checks its types and runs its tests |
| `fmt`, `clippy`, `build`, `test` | Formatting, lints as errors, the workspace, and `cargo test --workspace` |
| `features` | Compiles and lints Spinto with the default features (`mcp` and `sqlite`), `sqlite` alone, `postgres` alone, and `mcp` with `postgres` |
| `package` | `cargo package`: the package compiles on its own, and holds the built frontend and the third-party notices and nothing else of the repository. Nothing is published |
| `postgres` | There's a server, and its role can create databases |
| `real-*` | Every test marked `#[ignore]`, each with a real worker and a database of its own |
| `recovery` | The [recovery suite](recovery.md): workers killed and stopped around real runs |
| `sqlite` | One real run and one real batch on SQLite, compared on the page, in MCP and in the rows, and every MCP tool |
| `browser` | Playwright's browser is installed |
| `preview`, `preview-axe` | The preview's screenshots from fixtures, at three widths, light and dark, with no accessibility violation |
| `demo`, `lapsed-run` | Fills a PostgreSQL database with every state Spinto shows, a killed worker among them, and leaves one run whose worker died with nobody to take it over |
| `app`, `app-axe`, `exports` | The browser tests against that application, again with no accessibility violation |
| `mcp` | Every MCP tool over stdio and over HTTP, with the same answer from both |
| `read-only` | Every row of the runtime's nine tables hashes the same after `app`, `exports` and `mcp` as before, with no worker running |
| `laravel-new`, `minimal-host` | [A new application](#new-application) |

<a name="new-application"></a>
## A new application

`release.sh` ends with an application that isn't `examples/onboarding`. You can run that part by itself:

```shell
scripts/verify/fresh-host.sh ~/spinto-evidence/fresh-host
```

It makes an application with `laravel new <name> --rust`, adds Spinto the way [Installation](../installation.md) says, and starts a workflow with a retried step and a batch with a failing job. A real worker runs both. Then it opens every page and compares the run and the batch on the page, in MCP and in the rows.

On a second database it installs the last release, runs the same work, [upgrades](../installation.md#upgrading) to this commit, runs it again, [rolls back](../installation.md#rolling-back) and runs it once more. Every record stays the same on all three surfaces, each version's worker keeps recording observations, and the application proves which version it serves by the hash of its JavaScript. `FROM` names another release to start from.

With `APPLICATION=minimal`, the script writes a small application itself. Use it on a machine without the Laravel CLI. It isn't what a newcomer has, so it never counts as `laravel-new`: `release.sh` records the two apart, and `laravel-new` stays `blocked` until the CLI is there.

<a name="limits"></a>
## What it doesn't prove

It runs on one machine with one operating system. It opens no connection to Laravel Cloud, Amazon SQS or a Redis server, and measures nothing. The [compatibility page](../compatibility/laravel-rust.md#what-was-run) lists what was run and what wasn't.
