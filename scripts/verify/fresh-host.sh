#!/bin/bash -p
# Installs Spinto in a new application the way docs/installation.md says, and proves the install works:
# a real worker runs a workflow and a batch, and Spinto's pages, its MCP endpoint and the runtime's rows
# agree on them. Then it does what an upgrade does, from an earlier release to this commit on one
# database, and rolls the application back to that release on the same database.
#
#   scripts/verify/fresh-host.sh <evidence-dir>
#
#   LARAVEL_CLI   the Laravel CLI (default: laravel). It's a different program from the `laravel` command
#                 Herd and the older Composer installer provide, and without it the check is blocked.
#   APPLICATION=minimal  writes a small application itself instead. It proves less, because it isn't what a
#                 newcomer has, so `laravel-new` is then recorded as `notRun` and summary.json says which
#                 application it was.
#   FROM          the release to upgrade from and roll back to (default: v0.1.0). The application APPLICATION=minimal
#                 writes is built with exactly the laravel-rust each release's Cargo.lock holds, so it's rewritten
#                 between two that differ. A `laravel new` application isn't, so when the two are on different
#                 lines (0.1 and 0.4, say), those steps are blocked.
#   POSTGRES      the server to make scratch databases on (default: PGUSER, or your user name, at 127.0.0.1)
#
# It works on clones in a temporary directory, makes its own databases, and removes all of them when it
# ends. summary.json holds every check. It exits 1 when one failed and 2 when one was blocked. environment.sh drops
# every other environment variable, and checks.sh, the recorder, refuses uncommitted changes.
set -uo pipefail
case "$0" in */*) HERE="${0%/*}" ;; *) HERE=. ;; esac
# shellcheck source=scripts/verify/environment.sh
source "$HERE/environment.sh" || exit 1
# shellcheck source=scripts/verify/cleanup.sh
source "$HERE/cleanup.sh" || exit 1

OUT="${1:?usage: fresh-host.sh <evidence-dir>}"
REPO="$HERE/../.."
APPLICATION="${APPLICATION:-laravel-new}"
case "$APPLICATION" in
  laravel-new | minimal) ;;
  *) echo "APPLICATION is laravel-new or minimal, not $APPLICATION" >&2; exit 1 ;;
esac
STEPS=(prerequisites "$APPLICATION" clone add-spinto install install-run install-browse
  upgrade-from upgrade-from-run upgrade upgrade-run upgrade-browse rollback rollback-run rollback-browse)
REQUIRED="laravel-new ${STEPS[*]}"
# shellcheck source=scripts/verify/checks.sh
source "$HERE/checks.sh" || exit 1
VERIFY="$REPO/scripts/verify"
FROM="${FROM:-v0.1.0}"
# What the name means here: it may be another commit in the clone.
FROM_COMMIT="$(git -C "$REPO" rev-parse -q --verify "$FROM^{commit}")"
# The laravel-rust a commit locks, and its line: what Cargo treats as compatible.
runtime_of() {
  git -C "$REPO" show "$1:Cargo.lock" 2> /dev/null | sed -n '/^name = "laravel-rust"$/{n;s/^version = "\(.*\)"$/\1/p;}'
}
line_of() { case "$1" in 0.*) echo "${1%.*}" ;; *) echo "${1%%.*}" ;; esac; }
TO_RUNTIME="$(runtime_of "$SHA")"
FROM_RUNTIME="$(runtime_of "$FROM_COMMIT")"
# Set when the two releases can't be built into one application as it is.
CROSSING=""
[ "$(line_of "$FROM_RUNTIME")" = "$(line_of "$TO_RUNTIME")" ] || CROSSING=yes
# Set when the application has to be written again between them: the one this script writes pins its laravel-rust.
MOVING="$CROSSING"
[ "$APPLICATION" != minimal ] || [ "$FROM_RUNTIME" = "$TO_RUNTIME" ] || MOVING=yes
# laravel-rust 0.4 connects as `postgres` when the URL names no role, and psql as you. The URL names one, so both agree.
PG="${POSTGRES:-postgres://${PGUSER:-$(id -un)}@127.0.0.1}"

make_folder fresh-host || exit 1
WORK="$FOLDER"
HOST_DIR="$WORK/host"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$WORK/target}"
BIN="$CARGO_TARGET_DIR/debug/spinto-host"
DATABASES=()

clean_up() {
  local code=$?
  clean_up_what_ran
  cd / && remove_folder fresh-host "${WORK##*.}" "$WORK" || left_behind "couldn't remove $WORK"
  exit "$code"
}
trap clean_up EXIT
trap 'exit 130' INT TERM HUP
nothing_above "$WORK" || exit 1

missing() { echo "$1"; exit 77; }
# Goes into a folder of this run's own, or ends the step. Nothing a step writes ever lands anywhere else.
enter() { cd "$1" && [[ "$(pwd -P)/" = "$WORK/"* ]] || { echo "$1 isn't a folder of this run"; exit 1; }; }

prerequisites() (
  psql "$PG/postgres" -tAc 'select version()' || missing "no PostgreSQL server at $PG"
  [ -n "$FROM_COMMIT" ] || missing "no release $FROM in this clone; fetch its tags"
  [ "$FROM_COMMIT" != "$SHA" ] || missing "$FROM is this commit, and upgrading from it to itself proves nothing"
  [ -n "$TO_RUNTIME" ] && [ -n "$FROM_RUNTIME" ] || { echo "Cargo.lock doesn't say which laravel-rust is locked"; exit 1; }
  echo "note: upgrades from $FROM, commit $FROM_COMMIT, laravel-rust $FROM_RUNTIME to $TO_RUNTIME"
)

# `laravel new <name> --rust`, the way a newcomer starts.
laravel_new() (
  local cli="${LARAVEL_CLI:-laravel}" version
  version="$("$cli" --version 2>/dev/null | head -1)" || version="nothing"
  [[ "$version" = "Laravel CLI"* ]] \
    || missing "the Laravel CLI for Rust isn't installed: \`$cli --version\` says ${version:-nothing}, and it should start with Laravel CLI"
  enter "$WORK"
  "$cli" new spinto-host --rust --no-interaction && mv spinto-host "$HOST_DIR" || exit 1
  echo "note: $version, at $(command -v "$cli")"
)

# The clone the application depends on, as docs/installation.md has it.
clone() ( plain_git && git clone -q --template= "$REPO" "$WORK/spinto" )

# minimal_host <laravel-rust version> <commit>: writes the application, or writes it again for another version. It
# starts from the commit's Cargo.lock, so it gets the versions that commit was released with, not the newest ones.
minimal_host() (
  mkdir -p "$HOST_DIR/src" "$HOST_DIR/database/migrations" || exit 1
  enter "$HOST_DIR"
  [ ! -f "$REPO/rust-toolchain.toml" ] || cp "$REPO/rust-toolchain.toml" . || exit 1
  cat > Cargo.toml <<TOML || exit 1
[package]
name = "spinto-host"
version = "0.1.0"
edition = "2024"
publish = false

[lib]
name = "app"

[workspace]

[dependencies]
laravel-rust = { version = "=$1", features = ["database-postgres", "database-sqlite"] }
serde = { version = "1", features = ["derive"] }
TOML
  git -C "$REPO" show "$2:Cargo.lock" > Cargo.lock && echo "$1" > "$WORK/asked" || exit 1
  printf 'mod app;\n\npub use app::configure;\n' > src/lib.rs || exit 1
  printf 'fn main() -> std::process::ExitCode {\n    app::configure().run()\n}\n' > src/main.rs || exit 1
  # 0.1 takes the migrations as an expression; 0.2 and later want them declared at module level.
  if [ "$(line_of "$1")" = 0.1 ]; then
    cat > src/app.rs <<'RUST' || exit 1
use laravel::Application;
use laravel::foundation::ApplicationBuilder;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(laravel::db::migrations!("database/migrations"))
}
RUST
  else
    cat > src/app.rs <<'RUST' || exit 1
use laravel::Application;
use laravel::foundation::ApplicationBuilder;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
}
RUST
  fi
  echo 'laravel::cache::tables!();' > database/migrations/0001_01_01_000001_create_cache_table.rs || exit 1
  echo 'laravel::queue::tables!();' > database/migrations/0001_01_01_000002_create_jobs_table.rs
)

# What the installation guide has you add: the provider, who may look, and the workflow store's tables.
add_spinto() (
  enter "$HOST_DIR"
  cp "$VERIFY/host/verify_spinto.rs" src/verify_spinto.rs || exit 1
  perl -pi -e 's|^\[dependencies\]$|[dependencies]\nspinto = { path = "../spinto" }|' Cargo.toml
  perl -0pi -e 's/^mod app;/mod app;\nmod verify_spinto;/m' src/lib.rs
  perl -0pi -e 's/Application::configure\(\)\n/Application::configure()\n        .with_providers(|providers| {\n            providers.add(spinto::Spinto::new().authorize(crate::verify_spinto::SpintoAccess));\n        })\n/' src/app.rs
  ls database/migrations | grep -q workflow || echo 'laravel::workflow::tables!();' > database/migrations/2026_01_01_000000_create_workflow_tables.rs || exit 1
  cat Cargo.toml src/app.rs
  # Perl says nothing when it finds nothing to change.
  grep -q '^spinto = ' Cargo.toml && grep -q 'spinto::Spinto::new()' src/app.rs && grep -q 'mod verify_spinto;' src/lib.rs
)

# Puts the clone at a version, builds it into the application and runs the migrations: installing, upgrading and
# rolling back are the same four commands. The frontend and the application that were there before are removed first,
# so neither can stand in for one that isn't built.
install() (
  plain_git
  enter "$WORK/spinto"
  rm -f dist/app.js dist/app.css && git checkout -q --detach "$1" || exit 1
  [ "$(git rev-parse HEAD)" = "$(git rev-parse "$1^{commit}")" ] || { echo "the clone isn't at $1"; exit 1; }
  git log -1 --format='%H %s'
  npm ci && npm run build && [ -s dist/app.js ] && [ -s dist/app.css ] || exit 1
  changed="$(git status --porcelain)" && python3 -I "$VERIFY/same_files.py" . HEAD tracked || exit 1
  [ -z "$changed" ] || { echo "the build changed the source:"; echo "$changed"; exit 1; }
  enter "$HOST_DIR"
  rm -f "$BIN" && cargo build --bin spinto-host && [ -x "$BIN" ] || exit 1
  # What was built is what Cargo.lock says, for laravel-rust and every crate of its own.
  if [ "$APPLICATION" = minimal ]; then
    built="$(sed -n '/^name = "laravel-rust[a-z-]*"$/{n;s/^version = "\(.*\)"$/\1/p;}' Cargo.lock | sort -u | paste -sd' ' -)"
    [ "$built" = "$(cat "$WORK/asked")" ] \
      || { echo "the application is for laravel-rust $(cat "$WORK/asked"), and its Cargo.lock holds: ${built:-none}"; exit 1; }
    echo "built with laravel-rust $built"
  fi
  "$BIN" migrate --force && "$BIN" migrate:status
)

# install_release <commit> <laravel-rust version>: install, after moving the application to that release's laravel-rust
# when the two releases differ, which is what an application's owner has to do to take either step across two lines.
install_release() (
  if [ -n "$MOVING" ]; then
    [ "$APPLICATION" = minimal ] \
      || missing "$FROM is on laravel-rust $FROM_RUNTIME and this commit on $TO_RUNTIME: one application can't hold both, and only the one APPLICATION=minimal writes is moved between them"
    minimal_host "$2" "$1" && add_spinto || exit 1
  fi
  install "$1" || exit 1
  [ -z "$MOVING" ] || echo "note: the application was rewritten for laravel-rust $2, and built with it"
)

new_database() {
  local name="spinto_fresh_host_$$_${#DATABASES[@]}"
  createdb --maintenance-db "$PG/postgres" "$name" || return 1
  DATABASES+=("$name")
  export DATABASE_URL="$PG/$name"
}

# Everything the host reads from its environment, so that no .env decides anything.
environment() {
  export APP_ENV=local APP_DEBUG=true APP_KEY DB_CONNECTION=postgres WORKFLOW_STORE=database QUEUE_CONNECTION=database
  export SESSION_DRIVER=memory CACHE_STORE=memory LOG_CHANNEL=stderr LOG_LEVEL=info INERTIA_SSR=false SPINTO_MCP_TOKEN
  APP_KEY="base64:$(head -c 32 /dev/urandom | base64)"
  SPINTO_MCP_TOKEN="$(python3 -I -c 'import secrets; print(secrets.token_hex(32))')"
  PORT="$(python3 -I -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')"
  export APP_URL="http://127.0.0.1:$PORT"
}

observations() { psql "$DATABASE_URL" -tAc 'select count(*) from spinto_observations'; }

# Runs a workflow and a batch with a real worker, leaves their IDs in $WORK/$1, and checks that the
# version of Spinto in the application recorded what the worker did.
work() {
  local worker line waited=0 recorded
  cd "$HOST_DIR" || return 1
  recorded="$(observations)"
  "$BIN" queue:work > "$OUT/logs/worker-$1.log" 2>&1 &
  worker=$!
  PIDS+=("$worker")
  line="$("$BIN" verify:start | grep -o 'run=[^ ]* batch=[^ ]*')"
  echo "$line"
  echo "$line" | sed -E 's/run=([^ ]*) batch=([^ ]*)/\1 \2/' > "$WORK/$1"
  local run batch
  read -r run batch < "$WORK/$1" && [ -n "$batch" ] || { echo "the run and the batch didn't start"; stop_all; return 1; }
  until [ "$(psql "$DATABASE_URL" -tAc "select (select status from workflow_runs where id = '$run') || ' ' || (select pending_jobs = failed_jobs from job_batches where id = '$batch')")" = "completed true" ]; do
    sleep 0.5
    waited=$((waited + 1))
    if [ "$waited" -ge 180 ]; then
      echo "the run or the batch didn't finish in 90 seconds"
      stop_all
      return 1
    fi
  done
  stop_all || return 1
  echo "both finished; observations: $recorded before, $(observations) after"
  [ "$(observations)" -gt "$recorded" ]
}

# With no worker running, opens every page, compares the surfaces for the records named, and checks that
# the runtime's rows didn't change while it did.
browse() {
  local page record run batch code=0 answer served built
  "$VERIFY/runtime_hashes.sh" "$DATABASE_URL" > "$WORK/before.txt" || return 1
  cd "$HOST_DIR" || return 1
  "$BIN" serve --port "$PORT" > "$OUT/logs/serve-$1.log" 2>&1 &
  PIDS+=("$!")
  shift
  for _ in $(seq 100); do curl -s -o /dev/null "$APP_URL/spinto" && break; sleep 0.1; done
  for page in "" /runs /failures /waiting /workflows /queues /failed-jobs /batches /workers /traces /verification /environment; do
    answer="$(curl -s -o /dev/null -w '%{http_code}' "$APP_URL/spinto$page")"
    echo "$answer /spinto$page"
    [ "$answer" = 200 ] || code=1
  done
  served="$(curl -s "$APP_URL/vendor/spinto/app.js" | shasum -a 256)"
  built="$(shasum -a 256 < "$WORK/spinto/dist/app.js")"
  echo "== the frontend the application serves, and the one built from $(git -C "$WORK/spinto" describe --tags --always)"
  echo "$served"; echo "$built"
  [ -n "$built" ] && [ "$served" = "$built" ] || code=1
  for record in "$@"; do
    read -r run batch < "$WORK/$record"
    echo "== the run and the batch of $record"
    python3 -I "$VERIFY/compare_surfaces.py" "$APP_URL" "$DATABASE_URL" "$run" "$batch" || code=1
  done
  echo "== what Spinto says of its tables"
  python3 -I - <<'PY' || code=1
import json, os, urllib.request
body = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "get_runtime_capabilities", "arguments": {}}}
request = urllib.request.Request(os.environ["APP_URL"] + "/spinto/mcp", json.dumps(body).encode(), {
    "Authorization": "Bearer " + os.environ["SPINTO_MCP_TOKEN"], "Content-Type": "application/json",
    "Accept": "application/json, text/event-stream", "MCP-Protocol-Version": "2025-11-25"})
result = json.loads(urllib.request.urlopen(request).read())["result"]["structuredContent"]["result"]
history = result["queues"]["jobHistory"]
print(json.dumps({"store": result["schema"], "jobHistory": history}, indent=1))
assert result["schema"]["outcome"] == "pass", "the store's schema check"
assert history["state"] == "value" and history["value"]["schema"]["outcome"] == "pass", "Spinto's own tables"
PY
  stop_all || code=1
  "$VERIFY/runtime_hashes.sh" "$DATABASE_URL" > "$WORK/after.txt" || return 1
  echo "== the runtime's tables before and after browsing"
  diff "$WORK/before.txt" "$WORK/after.txt" && cat "$WORK/after.txt" || code=1
  return $code
}

# One step after another: the first that doesn't pass blocks the rest.
later=("${STEPS[@]}")
step() {
  local name="$1" rest
  shift
  later=("${later[@]:1}")
  check "$name" live "$@" && return 0
  for rest in ${later[@]+"${later[@]}"}; do skipped "$rest" live blocked "$name didn't pass"; done
  finish_checks
  exit $?
}

[ "$APPLICATION" = laravel-new ] || skipped laravel-new live notRun "APPLICATION=minimal: the application is one this script writes"
step prerequisites prerequisites
case "$APPLICATION" in
  laravel-new) step laravel-new laravel_new ;;
  minimal) step minimal minimal_host "$TO_RUNTIME" "$SHA" ;;
esac
step clone clone
step add-spinto add_spinto
environment

new_database || exit 1
step install install "$SHA"
step install-run work install-run
step install-browse browse install install-run

# $FROM to this commit, and back, on one database that each version's worker writes to.
new_database || exit 1
step upgrade-from install_release "$FROM_COMMIT" "$FROM_RUNTIME"
step upgrade-from-run work upgrade-from-run
step upgrade install_release "$SHA" "$TO_RUNTIME"
step upgrade-run work upgrade-run
step upgrade-browse browse upgrade upgrade-from-run upgrade-run
step rollback install_release "$FROM_COMMIT" "$FROM_RUNTIME"
step rollback-run work rollback-run
step rollback-browse browse rollback upgrade-from-run upgrade-run rollback-run

finish_checks
