# shellcheck shell=bash
# Shared helpers for the verification scripts. Source it after setting OUT to the evidence directory.
#
# Environment:
#   DATABASE_URL        the database to verify against (default: the example app's .env)
#   SPINTO_VERIFY_BIN   a prebuilt example binary (default: build it with cargo)
#
# The scripts write to the example app's database through its own commands and the workflow
# runtime. The only row they touch directly is a queued job, in the stranded-run scenario.

APP_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../examples/onboarding" && pwd)"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
cd "$APP_DIR" || exit 1

DB_URL="${DATABASE_URL:-$(grep '^DATABASE_URL=' .env | cut -d= -f2-)}"
export DATABASE_URL="$DB_URL"

WORKERS=()

q() { psql "$DB_URL" -v ON_ERROR_STOP=1 -tAc "$1"; }
stamp() { python3 -I -c 'import datetime;print(datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="milliseconds"))'; }
log() { echo "$(stamp) $*" | tee -a "$OUT/timeline.log" >&2; }

build_binary() {
  if [ -n "${SPINTO_VERIFY_BIN:-}" ]; then
    BIN="$SPINTO_VERIFY_BIN"
  else
    local target
    target="$(cargo metadata --format-version 1 --no-deps | python3 -I -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])')"
    BIN="$target/debug/onboarding"
    cargo build -q
  fi
  [ -x "$BIN" ] || { log "no example binary at $BIN"; exit 1; }
  log "binary $BIN sha256:$(shasum -a 256 "$BIN" | cut -c1-16) commit:$(git -C "$APP_DIR" rev-parse --short HEAD)$(git -C "$APP_DIR" diff --quiet HEAD || echo '+dirty')"
  log "database $(q "select current_database()") on $(q "select inet_server_addr() || ':' || inet_server_port()")"
}

# Starts a queue worker, logging to "$1.log" in the scenario's directory, and sets WORKER.
start_worker() {
  local name="$1"
  "$BIN" queue:work >> "${DIR:-$OUT}/$name.log" 2>&1 &
  WORKER=$!
  WORKERS+=("$WORKER")
  log "worker $name started pid=$WORKER"
}

# Stops a worker with a signal (TERM lets it finish its job, KILL doesn't) and waits for it.
stop_worker() {
  local pid="$1" signal="${2:-TERM}" waited=0
  kill -"$signal" "$pid" 2>/dev/null || true
  while kill -0 "$pid" 2>/dev/null; do
    sleep 0.2
    waited=$((waited + 1))
    if [ "$waited" -ge 300 ]; then
      log "worker pid=$pid still running 60s after SIG$signal; killing it"
      kill -KILL "$pid" 2>/dev/null || true
    fi
  done
  wait "$pid" 2>/dev/null || true
  log "worker pid=$pid stopped with SIG$signal"
}

stop_all_workers() {
  local pid
  for pid in "${WORKERS[@]:-}"; do
    [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null && stop_worker "$pid" TERM
  done
  WORKERS=()
}

trap 'stop_all_workers' EXIT
trap 'log "interrupted"; exit 130' INT TERM

# Polls a command until it succeeds or the time limit, in seconds, passes.
wait_until() {
  local what="$1" limit="$2" started=$SECONDS
  shift 2
  until "$@"; do
    if [ $((SECONDS - started)) -ge "$limit" ]; then
      log "timed out after ${limit}s waiting for: $what"
      return 1
    fi
    sleep 0.5
  done
  log "reached after $((SECONDS - started))s: $what"
}

run_status() { q "select status from workflow_runs where id = '$1'"; }
status_is() { [ "$(run_status "$1")" = "$2" ]; }
finished() { run_status "$1" | grep -qE '^(completed|failed|cancelled)$'; }
waiting_for_token() { [ "$(q "select count(*) from workflow_steps where run_id = '$1' and kind = 'wait' and status = 'pending'")" -ge 1 ]; }
step_status_is() { [ "$(q "select status from workflow_steps where run_id = '$1' and name = '$2'")" = "$3" ]; }
effects() { q "select count(*) from side_effects where run_id = '$1' and step = '$2'"; }
effects_at_least() { [ "$(effects "$1" "$2")" -ge "$3" ]; }
step_tries() { q "select coalesce((select tries from workflow_steps where run_id = '$1' and name = '$2'), 0)"; }
jobs_for() { q "select count(*) from jobs where payload like '%\"run_id\":\"$1\"%'"; }
due_jobs_for() { q "select count(*) from jobs where payload like '%\"run_id\":\"$1\"%' and available_at <= (now() at time zone 'utc')"; }
past_wake_at() { [ "$(q "select (now() at time zone 'utc') > wake_at + interval '$2 seconds' from workflow_runs where id = '$1'")" = t ]; }

# Starts a demo run and sets RUN and CUSTOMER.
start_run() {
  local output
  output="$("$BIN" demo:start "$@" 2>&1)" || { log "demo:start failed: $output"; return 1; }
  RUN="$(echo "$output" | grep -oE '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}' | head -1)"
  CUSTOMER="$(q "select value from workflow_attributes where run_id = '$RUN' and name = 'customer'")"
  echo "$RUN" > "$DIR/run-id.txt"
  log "started run=$RUN customer=$CUSTOMER with: demo:start $*"
}

# Writes the run's rows, its queued jobs and its side effects as JSON lines.
snapshot() {
  local name="$1"
  {
    echo "## taken $(stamp)"
    echo "## run"
    q "select row_to_json(r) from (select id, workflow, status, wake_at, leased_until, created_at, finished_at, purge_data, error from workflow_runs where id = '$RUN') r"
    echo "## steps"
    q "select row_to_json(s) from (select id, kind, name, status, tries, error, wake_at, started_at, finished_at from workflow_steps where run_id = '$RUN' order by id) s"
    echo "## jobs"
    q "select row_to_json(j) from (select id, queue, attempts, reserved_at, available_at from jobs where payload like '%\"run_id\":\"$RUN\"%' order by id) j"
    echo "## side_effects"
    q "select row_to_json(e) from (select step, attempt, created_at from side_effects where run_id = '$RUN' order by id) e"
  } > "$DIR/$name.jsonl"
  log "snapshot $name"
}

# Records the runtime's own view of the run, and what Spinto's reader makes of it.
record_views() {
  "$BIN" workflow:show "$RUN" > "$DIR/workflow-show.txt" 2>&1 || true
  "$BIN" workflow:show "$RUN" --json > "$DIR/workflow-show.json" 2>&1 || true
  "$BIN" demo:effects "$RUN" > "$DIR/side-effects.txt" 2>&1 || true
  compare_reader
}

# Compares the reader's spinto.v1 detail with the rows. Sets READER to match, mismatch or blocked.
compare_reader() {
  local code=0
  "$BIN" demo:reader "$RUN" > "$DIR/reader.json" 2> "$DIR/reader.stderr" || code=$?
  if [ "$code" -ne 0 ]; then
    READER="blocked"
    echo "READER BLOCKED: demo:reader exited $code: $(tr '\n' ' ' < "$DIR/reader.stderr")$(head -c 300 "$DIR/reader.json")" > "$DIR/reader-compare.txt"
    log "reader comparison blocked (exit $code)"
    return 0
  fi

  q "select row_to_json(r) from (select status from workflow_runs where id = '$RUN') r" > "$DIR/reader-rows.jsonl"
  q "select row_to_json(s) from (select kind, name, status, tries from workflow_steps where run_id = '$RUN' order by id) s" >> "$DIR/reader-rows.jsonl"

  if python3 -I - "$DIR/reader.json" "$DIR/reader-rows.jsonl" > "$DIR/reader-compare.txt" <<'PY'
import json, sys

detail = json.load(open(sys.argv[1]))
rows = [json.loads(line) for line in open(sys.argv[2]) if line.strip()]
run, steps = rows[0], rows[1:]
problems = []

if detail["run"]["statusRaw"] != run["status"]:
    problems.append(f"run status: reader {detail['run']['statusRaw']!r}, row {run['status']!r}")

entries = {(e["kindRaw"], e["name"]): e for e in detail["entries"]}
for step in steps:
    entry = entries.get((step["kind"], step["name"]))
    if entry is None:
        problems.append(f"entry {step['kind']} {step['name']!r} is in the rows but not the reader")
        continue
    if entry["statusRaw"] != step["status"]:
        problems.append(f"{step['name']!r} status: reader {entry['statusRaw']!r}, row {step['status']!r}")
    if entry["tries"] != step["tries"]:
        problems.append(f"{step['name']!r} tries: reader {entry['tries']}, row {step['tries']}")
if len(entries) != len(steps):
    problems.append(f"reader shows {len(entries)} entries, rows have {len(steps)}")

if problems:
    print("READER MISMATCH")
    print("\n".join(problems))
    sys.exit(1)
print(f"READER MATCH: run status {run['status']}, {len(steps)} entries with matching status and tries")
PY
  then
    READER="match"
  else
    READER="mismatch"
  fi
  log "reader comparison: $READER"
}

# Checks one expectation of the current scenario and records it.
expect() {
  local what="$1"
  shift
  if "$@"; then
    echo "ok    $what" >> "$DIR/checks.txt"
  else
    echo "FAIL  $what" >> "$DIR/checks.txt"
    FAILURES+=("$what")
  fi
}

# Runs one scenario function in its own evidence directory and writes its verdict line.
run_scenario() {
  local name="$1" fn="$2"
  DIR="$OUT/$name"
  mkdir -p "$DIR"
  : > "$DIR/checks.txt"
  FAILURES=()
  READER="not run"
  RUN=""
  log "=== scenario $name"

  if ! "$fn"; then
    FAILURES+=("the scenario stopped early; see timeline.log")
  fi
  stop_all_workers
  [ "$READER" = mismatch ] && FAILURES+=("the reader disagrees with the rows")

  local verdict
  if [ "${#FAILURES[@]}" -eq 0 ]; then
    verdict="VERDICT $name PASS run=$RUN reader=$READER"
  else
    verdict="VERDICT $name FAIL run=$RUN reader=$READER: $(IFS=';'; echo "${FAILURES[*]}")"
  fi
  echo "$verdict" | tee "$DIR/verdict.txt" >> "$OUT/verdicts.txt"
  log "$verdict"
}
