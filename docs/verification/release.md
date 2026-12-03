# Release verification

One command runs every check a release of Spinto needs, on your machine, and writes down what each one did:

```shell
scripts/verify/release.sh ~/spinto-evidence
```

Name a new folder each time, outside the repository. The script refuses one that isn't empty, because what an earlier run left could pass for this one's.

It works on the commit that's checked out, and refuses to start with uncommitted changes, so the evidence names one commit. The checks run in a clone of that commit, in a new folder in `TMPDIR` that's removed when the run ends, so you can go on working in your checkout. The clone has its own `target/` and `node_modules/`: a run compiles everything from nothing and needs about 8 GB. Before the first check, and again when the run ends, every file of the commit is compared with the clone's by what's in it. A commit, a file or an example application that isn't the one the checks used is a failure, `same-commit`. It never publishes, tags, pushes or deploys.

The script keeps these environment variables and drops every other one, such as `RUSTFLAGS`, `FORCE_COLOR` and `SPINTO_*`: `PATH`, `HOME`, `TMPDIR`, where your tools are, proxy settings, PostgreSQL's `PG*`, how much Cargo writes (`CARGO_INCREMENTAL`, `CARGO_PROFILE_DEV_DEBUG`), and the ones it asks for itself. The list is in `scripts/verify/environment.sh`. Git's settings, filters, hooks and templates of yours don't apply to the clone.

These still count:

- the programs in your `PATH`, and the toolchain rustup picks
- your tools' settings in your home folder, such as a `config.toml` in your Cargo home, a `rustfmt.toml` and an `.npmrc`
- `node_modules/` in a folder above the clone, for a package the lockfile doesn't have. A `.cargo/config.toml`, `rust-toolchain.toml`, `rustfmt.toml` or `clippy.toml` there ends the run before it starts, with its path

- [What it needs](#requirements)
- [Reading the summary](#summary)
- [The checks](#checks)
- [A new application](#new-application)
- [What it doesn't prove](#limits)

<a name="requirements"></a>
## What it needs

Rust, Node.js 22, Python 3, PostgreSQL's command-line tools, and a PostgreSQL server whose role can create databases. The server is `postgres://127.0.0.1` unless `POSTGRES` names another. The script creates each database it uses, and drops only those. A password in `POSTGRES` is left out of `summary.json`, `checks.jsonl` and the logs, where it reads `[password]`, and `clean-evidence` fails when any file of the evidence holds it or the one in `PGPASSWORD`: as it's written there, decoded, or by itself. A password that this repository's own files contain, such as `postgres`, isn't looked for by itself.

Playwright's browser comes from `npx playwright install chromium`, the `laravel-new` check needs the [Laravel CLI](https://laravel.com/rust/docs/installation), and the `audit-*` checks need `cargo install cargo-audit --locked` and a network. They fetch public advisory lists, and npm's own registry is told the names and versions in `package-lock.json`. Without one of these its check is `blocked`, so the verdict isn't `pass`.

<a name="summary"></a>
## Reading the summary

`summary.json` holds the commit, the toolchain, the hashes of both lockfiles, and one entry for each check, with the command, how long it took and the log it wrote. The command is a program with its arguments, or one of the functions in `release.sh` with the same name. `status` is one of four words:

| `status` | What it means |
| --- | --- |
| `pass` | The check ran and held |
| `fail` | The check ran and didn't hold |
| `blocked` | Something it needs is missing or didn't pass. `note` says what |
| `notRun` | You left it out with `ONLY` |

`summary.json` has one `verdict`: `pass`, `fail` or `incomplete` (nothing failed, but something was blocked or left out). Until the run ends it says `unfinished`, so a run that was killed halfway never says `pass`. A check that has more than one row counts by its worst one: nothing recorded later undoes a failure, a block or a check that wasn't run. To try again, start again in a new folder.

A check that couldn't run is never left out of the summary, and never counts as a pass. The script has a list of the checks there are, and one without a result fails. A browser test that finds nothing to look at gets a `blocked` row of its own, such as `app-left-out`, read from Playwright's own report. One that passed on its second try counts as a pass, and `note` names it. A unit test that's skipped fails `vitest`, and both tools refuse a test that's committed with `.only`. The script exits 0 when every check passed, 1 when one failed, and 2 when none failed but some didn't run. A process that ended by itself, or a database or a clone that couldn't be removed at the end, makes the verdict `fail` too. `leftBehind` names the database or the folder. Of a process it says only that one didn't stop the way it should, and the script's output has its number and status. If `summary.json` can't be written again by then, it keeps the verdict it had, and the script still doesn't exit 0 or 2. So go by the exit code first.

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
| `gate` | The gate's own test, `scripts/verify/checks_test.sh`: what the recorder makes of every exit code and order of rows, which folders a run removes and how it stops a process, what `compare_reader.py` and the recovery scripts make of the reader's answers, and what `release.sh` and `fresh-host.sh` say when a program fails, is blocked or leaves something out, with stand-ins for every program they call |
| `toolchain` | Records the toolchain and lockfiles, and fails when the [compatibility table](../compatibility/laravel-rust.md#supported-versions) doesn't list the locked `laravel-rust` |
| `npm-ci`, `frontend`, `types`, `vitest` | Installs the locked packages, builds the frontend, checks its types and runs its tests |
| `fmt`, `clippy`, `build`, `test` | Formatting, lints as errors, the workspace, and `cargo test --workspace` |
| `features` | Compiles and lints Spinto with the default features (`mcp` and `sqlite`), `sqlite` alone, `postgres` alone, and `mcp` with `postgres` |
| `package` | `cargo package`: the package compiles on its own, and holds the source, the migrations, the built frontend, the third-party notices and nothing else. Nothing is published |
| `audit-crate`, `audit-workspace`, `audit-example` | No known advisory applies, from RustSec and npm's registry, to three sets of dependencies: what a host gets with the crate (what it compiles, and the packages in `dist/THIRD-PARTY-NOTICES.md`), everything in the two lockfiles, and the example application's. Crates that are unmaintained, unsound or yanked are listed and don't fail it |
| `since-release` | Writes `since-release.txt`: every file and every test that differs from the release in `FROM`, by name. It fails when a migration that release shipped has changed. Everything else is for you to read |
| `postgres` | There's a server, and its role can create databases |
| `real-*` | Every test marked `#[ignore]`, each file with a real worker and a database of its own. A file whose tests didn't all run fails |
| `recovery` | The [recovery suite](recovery.md): workers killed and stopped around real runs, and Spinto's reader compared with the rows at every snapshot |
| `sqlite` | One real run and one real batch on SQLite, compared on the page, in MCP and in the rows, and every MCP tool |
| `browser` | Playwright's browser is installed |
| `preview`, `preview-axe` | The preview's screenshots from fixtures, at three widths, light and dark, with no accessibility violation |
| `demo`, `lapsed-run` | Fills a PostgreSQL database with every state Spinto shows, a killed worker among them, and leaves one run whose worker died with nobody to take it over |
| `app`, `app-axe`, `exports` | The browser tests against that application, again with no accessibility violation |
| `mcp` | Every MCP tool over stdio and over HTTP, with the same answer from both |
| `read-only` | Every row of the runtime's nine tables hashes the same after `app`, `exports` and `mcp` as before, with no worker running |
| `laravel-new`, `minimal-host` | [A new application](#new-application) |
| `same-commit`, `clean-evidence` | The clone's commit and tree and the example application are the ones the run started with, and no file holds the password in `POSTGRES` or `PGPASSWORD` |

<a name="new-application"></a>
## A new application

`release.sh` ends with an application that isn't `examples/onboarding`. You can run that part by itself:

```shell
scripts/verify/fresh-host.sh ~/spinto-evidence/fresh-host
```

It works in a temporary folder, and a step that finds itself anywhere else stops. It makes an application with `laravel new <name> --rust`, adds Spinto the way [Installation](../installation.md) says, and starts a workflow with a retried step and a batch with a failing job. A real worker runs both. Then it opens every page and compares the run and the batch on the page, in MCP and in the rows.

On a second database it installs the last release, runs the same work, [upgrades](../installation.md#upgrading) to this commit, runs it again, [rolls back](../installation.md#rolling-back) and runs it once more. Every record stays the same on all three surfaces, each version's worker keeps recording observations, and the application proves which version it serves by the hash of its JavaScript. Each install first removes the frontend and the application that were there, so one that isn't built is a failure and never the one before it. `FROM` names another release to start from, or any commit of your checkout, and the note of `prerequisites` says which commit it was. The commit under test is refused: upgrading from it to itself proves nothing.

With `APPLICATION=minimal`, the script writes a small application itself. Use it on a machine without the Laravel CLI. It isn't what a newcomer has, so it never counts as `laravel-new`: `release.sh` records the two apart, and `laravel-new` stays `blocked` until the CLI is there.

<a name="limits"></a>
## What it doesn't prove

No check has a time limit: one that hangs leaves the run `unfinished`, never a verdict.

A run that's killed with `SIGKILL` cleans nothing up. Its process number is in the name of everything it leaves, so look for that number and remove what you find by its full name:

- the clone, `spinto-release.<process>.<letters>` in `TMPDIR`
- the databases `spinto_release_<process>_<number>` and `spinto_fresh_host_<process>_<number>`: `psql -l` lists them, and `dropdb <name>` drops one
- workers and servers that still run: `ps` shows the clone's path in their command

`laravel-new`, `minimal-host` and `gate` are scripts of their own, with a number and a folder each: `spinto-fresh-host.<process>.<letters>` and `spinto-checks-test.<process>.<letters>`. They go on when `release.sh` is killed, and clean up after themselves unless they're killed too. A later run takes none of these folders for its own.

When `laravel new` makes a link to another folder inside the application, `fresh-host.sh` writes through it. A unit test that Vitest ran again and that passed then counts as a pass, and isn't named.

The gate's own test, `gate`, holds the rules its cases name. It doesn't show that the scripts have no other fault.

It runs on one machine with one operating system. It opens no connection to Laravel Cloud, Amazon SQS or a Redis server, and measures nothing. The [compatibility page](../compatibility/laravel-rust.md#what-was-run) lists what was run and what wasn't.
