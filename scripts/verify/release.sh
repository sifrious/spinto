#!/bin/bash -p
# Runs every check a release of Spinto needs, on this machine, against the commit that's checked out, and
# writes what each one did to <evidence-dir>/summary.json: `pass`, `fail`, `blocked` (something it needs is
# missing) or `notRun` (you left it out). It never publishes, tags, pushes or deploys.
#
#   scripts/verify/release.sh <evidence-dir>      a new folder each time, outside the repository
#   ONLY="npm-ci frontend clippy" scripts/verify/release.sh <evidence-dir>
#              runs the checks you name, so name what they need too; the others are `notRun`
#
#   POSTGRES   the server to make scratch databases on (default: PGUSER, or your user name, at 127.0.0.1).
#              The role needs CREATEDB. The script makes its own databases and drops only those.
#   FROM       the release to compare with and to upgrade from (default: v0.1.0), or another commit of this checkout
#   LARAVEL_CLI   passed on to fresh-host.sh
#
# The checks run in a clone of the commit, in a temporary folder with a target/ of its own, so nothing done to this
# checkout meanwhile changes a result. It takes about 8 GB, and the folder is removed when the run ends. environment.sh
# drops every other environment variable, such as RUSTFLAGS and FORCE_COLOR, and checks.sh, the recorder, ends the run
# as a failure when the clone's commit or tree moved while it ran.
#
# Evidence is kept apart: fixture/ holds pages drawn from recorded or synthetic props, live/ what a real
# worker, database and host did. It exits 0 when every check passed, 1 when one failed, and 2 when none
# failed but some didn't run.
set -uo pipefail
case "$0" in */*) HERE="${0%/*}" ;; *) HERE=. ;; esac
# shellcheck source=scripts/verify/environment.sh
source "$HERE/environment.sh" || exit 1
# shellcheck source=scripts/verify/cleanup.sh
source "$HERE/cleanup.sh" || exit 1

OUT="${1:?usage: release.sh <evidence-dir>}"
REPO="$(cd "$HERE/../.." && pwd -P)" || exit 1
# The second argument is there when the script starts over in its clone: checks.sh hands over the letters of the folder.
CLONE="" LETTERS="${2:-}"
if [ -n "$LETTERS" ]; then
  is_own release "$LETTERS" "${REPO%/*}" || { echo "usage: release.sh <evidence-dir>" >&2; exit 1; }
  CLONE="${REPO%/*}"
  trap 'remove_folder release "$LETTERS" "$CLONE"' EXIT
  trap 'exit 130' INT TERM HUP
fi
# A release's tag is the same in the clone. Any other name may not be, so it's taken for what it means here.
export FROM="${FROM:-v0.1.0}"
git -C "$REPO" rev-parse -q --verify "refs/tags/$FROM" > /dev/null \
  || FROM="$(git -C "$REPO" rev-parse -q --verify "$FROM^{commit}" || echo "$FROM")"
unset APPLICATION
# Every check there is. One that's missing from the run is a failure, so a new one goes in this list too.
REQUIRED="gate toolchain npm-ci frontend types vitest fmt clippy build test features package
  audit-crate audit-workspace audit-example since-release
  postgres real-mcp_runtime real-observations_postgres real-pagination real-queues_postgres real-reader_postgres recovery sqlite
  browser preview preview-axe demo lapsed-run app exports app-axe mcp read-only laravel-new minimal-host"
OWN_CLONE=yes
# shellcheck source=scripts/verify/checks.sh
source "$HERE/checks.sh" || exit 1
cd "$REPO" || exit 1
# laravel-rust 0.4 connects as `postgres` when the URL names no role, and psql as you. The URL names one, so both agree.
PG="${POSTGRES:-postgres://${PGUSER:-$(id -un)}@127.0.0.1}"
mkdir "$OUT/live" "$OUT/fixture" || exit 1

APP="$REPO/examples/onboarding"
# The clone's own, so no other checkout puts its build where a check looks.
export CARGO_TARGET_DIR="$REPO/target"
BIN="$CARGO_TARGET_DIR/debug/onboarding"
DATABASES=()

clean_up() {
  local code=$?
  clean_up_what_ran
  cd / && remove_folder release "$LETTERS" "$CLONE" || left_behind "couldn't remove $CLONE"
  exit "$code"
}
trap clean_up EXIT

# For a function with its body in (…): the check is blocked, and this is why.
missing() { echo "$1"; exit 77; }
free_port() { python3 -I -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'; }

# new_database <variable>: makes a database and puts its URL in the variable.
new_database() {
  local name="spinto_release_$$_${#DATABASES[@]}"
  createdb --maintenance-db "$PG/postgres" "$name" || return 1
  DATABASES+=("$name")
  printf -v "$1" '%s' "$PG/$name"
}

# needing "<checks>" <name> <evidence> <command...>: blocked unless every named check passed.
needing() {
  local needs="$1" need
  shift
  if [ -n "${ONLY:-}" ] && [[ " $ONLY " != *" $1 "* ]]; then
    skipped "$1" "$2" notRun "not in ONLY"
    return 1
  fi
  for need in $needs; do
    if ! passed "$need"; then
      skipped "$1" "$2" blocked "needs $need"
      return 1
    fi
  done
  check "$@"
}

# The example application's environment, so that no .env decides anything.
APP_KEY="base64:$(head -c 32 /dev/urandom | base64)"
SPINTO_MCP_TOKEN="$(python3 -I -c 'import secrets; print(secrets.token_hex(32))')"
# as_app <database url> <command...> replaces this shell, so `as_app … &` leaves the command's own PID in $!.
as_app() {
  local url="$1"
  shift
  cd "$APP" || exit 1
  case "$url" in sqlite:*) export DB_CONNECTION=sqlite ;; *) export DB_CONNECTION=postgres ;; esac
  export DATABASE_URL="$url" APP_KEY APP_ENV=local APP_DEBUG=true WORKFLOW_STORE=database QUEUE_CONNECTION=database \
    SESSION_DRIVER=memory CACHE_STORE=memory LOG_CHANNEL=stderr LOG_LEVEL=info MAIL_MAILER=log INERTIA_SSR=false \
    SPINTO_DEMO_OPEN=true SPINTO_VERIFY_BIN="$BIN"
  exec "$@"
}
in_app() { (as_app "$@"); }

# approve <database url> <customer>: waits up to 30 seconds for the customer's run to ask for its approval.
approve() {
  local tries
  for tries in $(seq 60); do
    in_app "$1" "$BIN" demo:approve "$2" 2>&1 | grep 'Delivered the decision' && return 0
    sleep 0.5
  done
  echo "the run of customer $2 never waited for its approval"
  return 1
}

# serve <database url> <log>: starts the example and sets APP_URL.
serve() {
  local port
  port="$(free_port)"
  export APP_URL="http://127.0.0.1:$port" SPINTO_MCP_TOKEN
  as_app "$1" "$BIN" serve --port "$port" > "$2" 2>&1 &
  SERVER=$!
  PIDS+=("$SERVER")
  for _ in $(seq 100); do curl -s -o /dev/null "$APP_URL/spinto" && return 0; sleep 0.1; done
  echo "the example didn't start; see $2"
  return 1
}

# --- The source

toolchain() {
  python3 -I - "$OUT/toolchain.json" <<'PY'
import hashlib, json, pathlib, re, subprocess, sys

def said(*command):
    try:
        return subprocess.run(command, capture_output=True, text=True).stdout.strip().splitlines()[0]
    except (OSError, IndexError):
        return None

lock = pathlib.Path("Cargo.lock").read_text()
runtime = re.search(r'name = "laravel-rust"\nversion = "([^"]+)"', lock).group(1)
table = pathlib.Path("docs/compatibility/laravel-rust.md").read_text()
facts = {
    "rustc": said("rustc", "-V"), "cargo": said("cargo", "-V"), "node": said("node", "-v"), "npm": said("npm", "-v"),
    "psql": said("psql", "-V"), "system": said("uname", "-srm"), "laravelRust": runtime,
    "locks": {name: hashlib.sha256(pathlib.Path(name).read_bytes()).hexdigest() for name in ("Cargo.lock", "package-lock.json")},
}
pathlib.Path(sys.argv[1]).write_text(json.dumps(facts, indent=2) + "\n")
print(json.dumps(facts, indent=2))
if f"| {runtime} |" not in table:
    sys.exit(f"docs/compatibility/laravel-rust.md doesn't list laravel-rust {runtime}, which Cargo.lock pins")
PY
}

# Every combination of features a host may choose. The lints compile the tests too, and with them both databases, so
# each combination is also checked the way a host compiles it. Other combinations need a database and aren't supported.
features() {
  local chosen
  for chosen in "" "--no-default-features --features sqlite" "--no-default-features --features postgres" "--no-default-features --features mcp,postgres"; do
    echo "== ${chosen:-the default features}"
    # shellcheck disable=SC2086
    cargo check --locked -p spinto $chosen && cargo clippy --locked -p spinto $chosen --all-targets -- -D warnings || return 1
  done
}

# The example application the live checks run, and its hash, which is compared again when the run ends.
build() {
  cargo build --locked --workspace || return 1
  shasum -a 256 "$BIN" > "$OUT/under-test.sha256" || return 1
  echo "note: $(cut -c1-64 "$OUT/under-test.sha256") is the example application"
}

# The package a host would download: that it compiles on its own, and that it holds these files and nothing else.
# Git ignores the built dist/, which is why Cargo needs --allow-dirty.
package() {
  cargo package --locked --allow-dirty -p spinto || return 1
  local list other
  list="$(cargo package --locked --allow-dirty -p spinto --list)"
  echo "$list"
  for file in dist/app.js dist/app.css dist/THIRD-PARTY-NOTICES.md LICENSE.md README.md build.rs src/lib.rs; do
    grep -qx "$file" <<< "$list" || { echo "the package lacks $file"; return 1; }
  done
  other="$(grep -vxE 'src/[a-z_/]+\.rs|database/migrations/[a-z0-9_]+\.rs|dist/(app\.js|app\.css|THIRD-PARTY-NOTICES\.md)|build\.rs|Cargo\.(toml|toml\.orig|lock)|\.cargo_vcs_info\.json|README\.md|LICENSE\.md' <<< "$list")"
  [ -z "$other" ] || { echo "the package shouldn't hold $other"; return 1; }
}

# Every unit test. Vitest passes when one was skipped, and this doesn't: it names the ones that didn't run.
vitest() {
  npx vitest run --reporter=default --reporter=json --outputFile.json="$OUT/logs/vitest.json" || return 1
  python3 -I - "$OUT/logs/vitest.json" <<'PY'
import json, sys
tests = [test for file in json.load(open(sys.argv[1]))["testResults"] for test in file["assertionResults"]]
left = [f"{test['status']}: {test['fullName']}" for test in tests if test["status"] != "passed"]
print(f"{len(tests) - len(left)} passed", *left, sep="\n")
sys.exit(bool(left) or not tests)
PY
}

# Known advisories for what a host gets with the crate, for everything the workspace builds and tests with, and
# for the example application. The advisory lists are fetched; nothing of this repository is sent but the names
# and versions npm asks about.
audit() { python3 -I scripts/verify/audit.py "$1"; }

# What changed since the release: every file and every test, by name. It's there to be read.
since_release() (
  git rev-parse --verify --quiet "$FROM^{commit}" || missing "no release $FROM in this clone; fetch its tags"
  python3 -I scripts/verify/since_release.py "$FROM" "$SHA" "$OUT/since-release.txt"
)

check gate static scripts/verify/checks_test.sh
check toolchain static toolchain
check npm-ci static npm ci
needing npm-ci frontend static npm run build
needing npm-ci types static npx tsc --noEmit
needing npm-ci vitest fixture vitest
check fmt static cargo fmt --check
needing frontend clippy static cargo clippy --locked --workspace --all-targets -- -D warnings
needing frontend build static build
needing build test fixture cargo test --locked --workspace --no-fail-fast
needing frontend features static features
needing frontend package static package
needing frontend audit-crate static audit crate
needing npm-ci audit-workspace static audit workspace
check audit-example static audit example
check since-release static since_release

# --- Real workers and databases

postgres() (
  psql "$PG/postgres" -tAc 'select version()' || missing "no PostgreSQL server at $PG"
  [ "$(psql "$PG/postgres" -tAc 'select rolcreatedb or rolsuper from pg_roles where rolname = current_user')" = t ] \
    || missing "the role at $PG can't create databases"
)
check postgres live postgres

# The ignored tests of one file, on the database in DATABASE. All of them have to run: a filter that finds none
# passes too.
real() (
  export "$2=$DATABASE"
  cargo test --locked --test "$1" -- --ignored --test-threads=1 || exit 1
  wanted="$(grep -c '#\[ignore' "tests/$1.rs")"
  ran="$(grep -oE '^test result: ok\. [0-9]+ passed' "$OUT/logs/real-$1.log" | grep -oE '[0-9]+')"
  [ "$ran" = "$wanted" ] || { echo "tests/$1.rs has $wanted ignored tests, and ${ran:-none} ran"; exit 1; }
)

# Every test file with an ignored test names the variable its database goes in: SPINTO_<…>_DATABASE_URL.
for file in $(grep -l '#\[ignore' tests/*.rs); do
  name="$(basename "$file" .rs)"
  variable="$(grep -oE 'SPINTO_[A-Z]+_DATABASE_URL' "$file" | head -1)"
  if [ -z "$variable" ]; then
    skipped "real-$name" live blocked "$file doesn't say which variable its database goes in"
  elif passed postgres && new_database DATABASE; then
    needing "build" "real-$name" live real "$name" "$variable"
  else
    skipped "real-$name" live blocked "needs postgres"
  fi
done

recovery() { in_app "$1" "$BIN" migrate --force && in_app "$1" "$REPO/scripts/verify/recovery-suite.sh" "$OUT/live/recovery"; }
if passed postgres && new_database url; then
  needing "build" recovery live recovery "$url"
else
  skipped recovery live blocked "needs postgres"
fi

# Every MCP tool over stdio, with this database's environment, and over the HTTP of the server that's running.
sweep() { in_app "$1" python3 -I "$REPO/scripts/verify/mcp_sweep.py" "$APP" "$BIN" "${APP_URL:-}" "$2"; }

# One real run and one batch on SQLite, read through the page, MCP and the rows.
sqlite() {
  local file="$OUT/live/sqlite.db" url worker run batch output customer waited=0 code=0
  url="sqlite://$file?mode=rwc"
  rm -f "$file"*
  in_app "$url" "$BIN" migrate --force || return 1
  as_app "$url" "$BIN" queue:work > "$OUT/logs/sqlite-worker.log" 2>&1 &
  worker=$!
  PIDS+=("$worker")
  output="$(in_app "$url" "$BIN" demo:start --failures 1 --pack-seconds 1 --cooling-off 1 --retry-backoff 1 2>&1)"
  echo "$output"
  run="$(grep -oE '[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}' <<< "$output" | head -1)"
  customer="$(grep -oE 'customer [0-9]+' <<< "$output" | grep -oE '[0-9]+')"
  output="$(in_app "$url" "$BIN" demo:batch --seconds 1 2>&1)"
  echo "$output"
  batch="$(grep -oE '[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}' <<< "$output" | head -1)"
  approve "$url" "$customer" || { stop "$worker"; return 1; }
  until [ "$(python3 -I - "$file" "$run" "$batch" <<'PY'
import sqlite3, sys
db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True, timeout=10)
print(db.execute("select status from workflow_runs where id = ?", sys.argv[2:3]).fetchone()[0], db.execute("select pending_jobs = failed_jobs from job_batches where id = ?", sys.argv[3:4]).fetchone()[0])
PY
)" = "completed 1" ]; do
    sleep 0.5
    waited=$((waited + 1))
    [ "$waited" -ge 240 ] && { echo "the run or the batch didn't finish"; stop "$worker"; return 1; }
  done
  stop "$worker" || return 1
  serve "$url" "$OUT/logs/sqlite-serve.log" || return 1
  python3 -I scripts/verify/compare_surfaces.py "$APP_URL" "$url" "$run" "$batch" || code=1
  sweep "$url" "$OUT/live/mcp-sqlite" || code=1
  stop "$SERVER" || code=1
  return $code
}
needing "build" sqlite live sqlite

# --- The dashboard on real data, with no worker running, so that nothing but Spinto could write

demo() { in_app "$1" env SERVE=0 "$REPO/scripts/demo/launch.sh" "$OUT/live/demo"; }

# A run whose worker was killed in the middle of a step, with no other worker to take it over, and whose
# lease then ran out. The store still says it's running.
lapsed_run() {
  local worker output run customer
  as_app "$1" "$BIN" queue:work > "$OUT/logs/lapsed-run-worker.log" 2>&1 &
  worker=$!
  PIDS+=("$worker")
  output="$(in_app "$1" "$BIN" demo:start --failures 0 --pack-seconds 600 2>&1)"
  echo "$output"
  run="$(grep -oE '[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}' <<< "$output" | head -1)"
  customer="$(grep -oE 'customer [0-9]+' <<< "$output" | grep -oE '[0-9]+')"
  approve "$1" "$customer" || { stop "$worker"; return 1; }
  until_row "$1" "select 1 from side_effects where run_id = '$run' and step = 'build welcome pack'" 60 || { stop "$worker"; return 1; }
  stop "$worker" KILL || return 1
  until_row "$1" "select 1 from workflow_runs where id = '$run' and status = 'running' and leased_until < now() at time zone 'utc'" 180
}
# until_row <database url> <query> <seconds>
until_row() {
  local deadline=$((SECONDS + $3))
  until [ "$(psql "$1" -tAc "$2")" = 1 ]; do
    [ "$SECONDS" -ge "$deadline" ] && { echo "not within $3 seconds: $2"; return 1; }
    sleep 0.5
  done
}

browser() (
  node -e 'const {chromium} = require("@playwright/test"); if (!require("fs").existsSync(chromium.executablePath())) process.exit(1)' \
    || missing "Playwright's browser isn't installed: npx playwright install chromium"
)
# One project's browser tests. Playwright's own report says how many ran and how, so its text decides nothing.
playwright() {
  local project="$1" evidence="$2"
  SPINTO_PREVIEW_PORT="$PREVIEW_PORT" SPINTO_APP_URL="${APP_URL:-}" SPINTO_EVIDENCE="$evidence" \
    PLAYWRIGHT_JSON_OUTPUT_FILE="$OUT/logs/$project.json" npx playwright test --project "$project" --reporter=list,json || return 1
  python3 -I scripts/verify/browser_tests.py "$OUT/logs/$project.json"
}
# Every page axe looked at, and that it found nothing on any of them.
axe() {
  python3 -I - "$1" <<'PY'
import json, pathlib, sys
results = sorted(pathlib.Path(sys.argv[1]).rglob("*.axe.json"))
found = [(path.name, len(json.loads(path.read_text())["violations"])) for path in results]
for name, count in found:
    print(count, name)
print(f"{len(found)} pages, {sum(count for _, count in found)} violations")
sys.exit(not found or any(count for _, count in found))
PY
}
PREVIEW_PORT="$(free_port)"

# A browser test that found nothing to look at skips itself. That's recorded, so it can't pass for a pass.
left_out() {
  local why
  passed "$1" || return
  why="$(python3 -I scripts/verify/browser_tests.py "$OUT/logs/$1.json" skipped)" || why="its report can't be read"
  [ -z "$why" ] || skipped "$1-left-out" "$2" blocked "$why"
}

needing "npm-ci" browser static browser
needing "browser" preview fixture playwright preview "$OUT/fixture/screens"
left_out preview fixture
needing "preview" preview-axe fixture axe "$OUT/fixture/screens"

if passed postgres && new_database DEMO_URL; then
  needing "build" demo live demo "$DEMO_URL"
else
  skipped demo live blocked "needs postgres"
fi
needing "demo" lapsed-run live lapsed_run "${DEMO_URL:-}"
if passed demo; then
  scripts/verify/runtime_hashes.sh "$DEMO_URL" > "$OUT/live/runtime-before.txt"
  serve "$DEMO_URL" "$OUT/logs/serve.log"
fi
needing "demo browser" app live playwright app "$OUT/live/screens"
left_out app live
needing "demo browser" exports live playwright exports "$OUT/live/exports"
left_out exports live
needing "app" app-axe live axe "$OUT/live/screens"
needing "demo" mcp live sweep "${DEMO_URL:-}" "$OUT/live/mcp"

# The rows of the runtime's tables, before and after all of that.
read_only() {
  scripts/verify/runtime_hashes.sh "$DEMO_URL" > "$OUT/live/runtime-after.txt" || return 1
  cat "$OUT/live/runtime-after.txt"
  diff "$OUT/live/runtime-before.txt" "$OUT/live/runtime-after.txt"
}
if ran app && ran exports && ran mcp; then
  check read-only live read_only
else
  skipped read-only live blocked "needs app, exports and mcp to have run"
fi

# --- A new application. `laravel-new` is one from `laravel new <name> --rust`, as a newcomer has.
# `minimal-host` is a small one the script writes, which proves less and never stands in for the first.

# What the run inside says. The minimal application leaves `laravel-new` out on purpose, and that's the only row it
# may leave out. Any other one that's blocked or wasn't run stays that way here.
fresh_host() (
  out="$OUT/live/$1" code=0
  ONLY="" APPLICATION="$1" POSTGRES="$PG" scripts/verify/fresh-host.sh "$out" || code=$?
  if [ "$1" = minimal ]; then nested "$code" "$out" laravel-new; else nested "$code" "$out"; fi
)
needing "postgres frontend" laravel-new live fresh_host laravel-new
needing "postgres frontend" minimal-host live fresh_host minimal

finish_checks
