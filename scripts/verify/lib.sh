# shellcheck shell=bash
# Shared helpers for the verification scripts. Source it after setting OUT to the evidence directory.
#
# Environment:
#   DATABASE_URL        the database to verify against (default: the example app's .env)
#   SPINTO_VERIFY_BIN   a prebuilt example binary (default: build it with cargo)
#
# The scripts write to the example app's database through its own commands and the workflow
# runtime. The only row they touch directly is a queued job, in the stranded-run scenario.

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck source=scripts/verify/cleanup.sh
source "$REPO_DIR/scripts/verify/cleanup.sh" || exit 1
APP_DIR="$REPO_DIR/examples/onboarding"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
cd "$APP_DIR" || exit 1

DB_URL="${DATABASE_URL:-$(grep '^DATABASE_URL=' .env | cut -d= -f2-)}"
export DATABASE_URL="$DB_URL"

# Why the scenario fails, when it does.
FAILURES=()

q() { psql "$DB_URL" -v ON_ERROR_STOP=1 -tAc "$1"; }
stamp() { python3 -I -c 'import datetime;print(datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="milliseconds"))'; }
log() { echo "$(stamp) $*" | tee -a "$OUT/timeline.log" >&2; }

build_binary() {
  if [ -n "${SPINTO_VERIFY_BIN:-}" ]; then
    BIN="$SPINTO_VERIFY_BIN"
  else
    # Build from the repository root, so the binary embeds this checkout's frontend build.
    local target
    target="$(cd "$REPO_DIR" && cargo metadata --format-version 1 --no-deps | python3 -I -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])')"
    BIN="$target/debug/onboarding"
    (cd "$REPO_DIR" && cargo build -q -p onboarding) || { log "cargo build failed"; exit 1; }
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
  PIDS+=("$WORKER")
  log "worker $name started pid=$WORKER"
}

# stop_worker <pid> [TERM|KILL]: one that had ended by itself, or doesn't end the way the signal has it, is a reason for
# the scenario to fail.
stop_worker() {
  local code=0
  stop "$@" > /dev/null || code=1
  log "worker: $ENDED"
  [ "$code" = 0 ] || FAILURES+=("worker: $ENDED")
  return $code
}

stop_all_workers() {
  local pid code=0
  for pid in ${PIDS[@]+"${PIDS[@]}"}; do stop_worker "$pid" || code=1; done
  return $code
}

trap 'code=$?; stop_all_workers || [ "$code" != 0 ] || code=1; exit "$code"' EXIT
trap 'log "interrupted"; exit 130' INT TERM

# run <command...>: runs one of the application's commands, and keeps what it said. One that fails is a reason for the
# scenario to fail, whatever the rows say later.
run() {
  local said code=0
  said="$("$BIN" "$@" 2>&1)" || code=$?
  echo "$said" >> "$DIR/commands.log"
  log "$* exited with $code: $(tr '\n' ' ' <<< "$said")"
  [ "$code" = 0 ] || FAILURES+=("$* exited with $code")
  return $code
}

# Polls a command until it succeeds or the time limit, in seconds, passes.
wait_until() {
  local what="$1" limit="$2" started=$SECONDS
  shift 2
  until "$@"; do
    if [ $((SECONDS - started)) -ge "$limit" ]; then
      log "timed out after ${limit}s waiting for: $what"
      record_stall "$what"
      return 1
    fi
    sleep 0.5
  done
  log "reached after $((SECONDS - started))s: $what"
}

# Records why a wait may have timed out: the workers, the database's sessions, and the run's jobs.
record_stall() {
  local file="${DIR:-$OUT}/stall-$(date -u +%H%M%S).txt" pid
  {
    echo "## waiting for: $1, at $(stamp)"
    echo "## workers (pid %cpu state elapsed)"
    for pid in ${PIDS[@]+"${PIDS[@]}"}; do
      ps -o pid=,%cpu=,state=,etime= -p "$pid" 2>/dev/null
    done
    echo "## sessions"
    q "select row_to_json(a) from (select pid, application_name, state, wait_event_type, wait_event, xact_start, left(query, 120) as query from pg_stat_activity where datname = current_database() and pid <> pg_backend_pid()) a"
    echo "## the run"
    [ -n "${RUN:-}" ] && q "select row_to_json(r) from (select status, wake_at, leased_until, finished_at from workflow_runs where id = '$RUN') r"
    echo "## every queued job"
    q "select row_to_json(j) from (select id, queue, attempts, reserved_at, available_at, available_at <= (now() at time zone 'utc') as due, payload like '%\"run_id\":\"${RUN:-none}\"%' as this_run from jobs order by id) j"
  } > "$file" 2>&1
  log "recorded the stall in $file"
}

run_status() { q "select status from workflow_runs where id = '$1'"; }
status_is() { [ "$(run_status "$1")" = "$2" ]; }
observed() { [ "$(q "select count(*) from spinto_observations where subject = '$1'")" -ge 1 ]; }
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

# Writes the run's rows, its queued jobs and its side effects as JSON lines, then compares what
# Spinto's reader shows at that moment with the rows and with `workflow:show --json`.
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
  # Spinto's observer writes every two seconds. Before that, the reader has no observation of the run to check.
  wait_until "Spinto's observer has written about the run" 10 observed "$RUN" || true
  compare_reader "$name"
}

# Records the runtime's own view of the finished run, to be read. compare_reader is what checks workflow:show.
record_views() {
  "$BIN" workflow:show "$RUN" > "$DIR/workflow-show.txt" 2>&1 || true
  "$BIN" workflow:show "$RUN" --json > "$DIR/workflow-show.json" 2>&1 || true
  "$BIN" demo:effects "$RUN" > "$DIR/side-effects.txt" 2>&1 || true
}

# The reader's result for the scenario is its worst snapshot: a later one never makes it better.
reader_was() {
  case "$READER $1" in
    "mismatch "* | "blocked blocked" | "blocked match") ;;
    *) READER="$1" ;;
  esac
}

# The rows the reader is compared with: the run's, and one for each of its steps.
reader_rows() {
  q "select row_to_json(r) from (select status from workflow_runs where id = '$RUN') r" \
    && q "select row_to_json(s) from (select kind, name, status, tries from workflow_steps where run_id = '$RUN' order by id) s"
}

# Compares the reader's spinto.v1 detail with the rows and with `workflow:show --json`, the way the
# reader's own PostgreSQL test does, and with what the reader's evidence checks say themselves.
# The worker keeps going while this runs, so the rows are read before and after. Only when they moved in between is
# a disagreement about them read again, and every read's files are kept. Anything else counts the first time.
# Updates READER: match, blocked (the reader couldn't read, one of its checks didn't pass or wasn't there, or the rows
# moved every time) or mismatch.
compare_reader() {
  local stage="$1" code attempt said prefix
  mkdir -p "$DIR/reader"

  for attempt in 1 2 3 4 5; do
    prefix="$DIR/reader/$stage"
    [ "$attempt" -eq 1 ] || prefix="$prefix-read-$attempt"
    code=0
    reader_rows > "$prefix.before.jsonl" || code=$?
    "$BIN" demo:reader "$RUN" > "$prefix.json" 2> "$prefix.stderr" || code=$?
    "$BIN" workflow:show "$RUN" --json > "$prefix.cli.json" 2>/dev/null || true
    reader_rows > "$prefix.rows.jsonl" || code=$?
    if [ "$code" -ne 0 ]; then
      echo "READER BLOCKED: the rows or demo:reader couldn't be read: exit $code: $(tr '\n' ' ' < "$prefix.stderr")" > "$prefix.compare.txt"
      log "reader at $stage: blocked (exit $code)"
      reader_was blocked
      return 0
    fi

    python3 -I "$REPO_DIR/scripts/verify/compare_reader.py" "$prefix.json" "$prefix.rows.jsonl" "$prefix.cli.json" "$prefix.before.jsonl" > "$prefix.compare.txt" || code=$?
    said="$(tr '\n' ' ' < "$prefix.compare.txt")"
    log "reader at $stage, read $attempt: $said"
    case "$code" in
      0) reader_was match; return 0 ;;
      75) sleep 0.5 ;;
      77) reader_was blocked; return 0 ;;
      *) reader_was mismatch; return 0 ;;
    esac
  done
  log "reader at $stage: the rows moved during all $attempt reads"
  reader_was blocked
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

# Runs one scenario function in its own evidence directory and writes its verdict line: FAIL when an
# expectation didn't hold or the reader disagreed, BLOCKED when it all held and the reader couldn't be
# compared at every snapshot, or at none, and PASS otherwise.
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
  [ "$READER" = mismatch ] && FAILURES+=("the reader disagrees with the rows or workflow:show")

  local verdict
  if [ "${#FAILURES[@]}" -gt 0 ]; then
    verdict="VERDICT $name FAIL run=$RUN reader=$READER: $(IFS=';'; echo "${FAILURES[*]}")"
  elif [ "$READER" = match ]; then
    verdict="VERDICT $name PASS run=$RUN reader=match"
  else
    verdict="VERDICT $name BLOCKED run=$RUN reader=$READER"
  fi
  echo "$verdict" | tee "$DIR/verdict.txt" >> "$OUT/verdicts.txt"
  log "$verdict"
}

# Adds the suite's line to verdicts.txt and returns its exit code: 0 when every one of the scenarios
# passed, 1 when one failed or has no verdict, and 77 when none did and one was blocked.
# finish_suite <how many scenarios there are>
finish_suite() {
  local passed blocked verdict=FAIL code=1
  passed="$(grep -c '^VERDICT [^ ]* PASS ' "$OUT/verdicts.txt")"
  blocked="$(grep -c '^VERDICT [^ ]* BLOCKED ' "$OUT/verdicts.txt")"
  if [ "$1" -gt 0 ] && [ "$passed" -eq "$1" ]; then
    verdict=PASS code=0
  elif [ "$1" -gt 0 ] && [ $((passed + blocked)) -eq "$1" ]; then
    verdict=BLOCKED code=77
  fi
  echo "SUITE $verdict $passed/$1" | tee -a "$OUT/verdicts.txt"
  return $code
}
