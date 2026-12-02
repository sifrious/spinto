#!/usr/bin/env bash
# Kill a real queue worker in the middle of a durable workflow step, start another, and record what the
# runtime persisted at every stage. Needs the example app's database migrated.
#
#   scripts/verify/worker-interruption.sh <evidence-dir>
set -euo pipefail

APP_DIR="$(cd "$(dirname "$0")/../../examples/onboarding" && pwd)"
OUT="${1:?usage: worker-interruption.sh <evidence-dir>}"
mkdir -p "$OUT"
cd "$APP_DIR"

DB_URL="$(grep '^DATABASE_URL=' .env | cut -d= -f2-)"
q() { psql "$DB_URL" -tAc "$1"; }
stamp() { python3 -I -c 'import datetime;print(datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="milliseconds"))'; }
log() { echo "$(stamp) $*" | tee -a "$OUT/timeline.log"; }

TARGET="$(cargo metadata --format-version 1 --no-deps | python3 -I -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])')"
BIN="$TARGET/debug/onboarding"
cargo build -q
log "binary $BIN ($(shasum -a 256 "$BIN" | cut -c1-16))"

snapshot() {
  local name="$1"
  {
    echo "## run"; q "select row_to_json(r) from (select id, workflow, status, wake_at, leased_until, created_at, finished_at, error from workflow_runs where id = '$RUN') r"
    echo "## steps"; q "select row_to_json(s) from (select id, kind, name, status, tries, error, wake_at, started_at, finished_at from workflow_steps where run_id = '$RUN' order by id) s"
    echo "## jobs"; q "select row_to_json(j) from (select id, attempts, reserved_at, available_at from jobs where payload like '%$RUN%') j"
    echo "## side_effects"; q "select row_to_json(e) from (select step, attempt, created_at from side_effects where run_id = '$RUN' order by id) e"
  } > "$OUT/$name.jsonl"
  log "snapshot $name"
}

"$BIN" queue:work > "$OUT/worker-a.log" 2>&1 &
WORKER_A=$!
log "worker A started pid=$WORKER_A"

START="$("$BIN" demo:start --failures 2 --pack-seconds 30 2>&1)"
RUN="$(echo "$START" | grep -oE '[0-9a-f]{8}-[0-9a-f-]{27}')"
CUSTOMER="$(q "select attributes.value from workflow_attributes attributes where run_id = '$RUN' and name = 'customer'")"
log "started run=$RUN customer=$CUSTOMER"
echo "$RUN" > "$OUT/run-id.txt"

until [ "$(q "select status from workflow_runs where id = '$RUN'")" = waiting ]; do sleep 0.5; done
snapshot 01-waiting-for-approval

"$BIN" demo:approve "$CUSTOMER" 2>&1 | tee -a "$OUT/timeline.log"
log "approval delivered"

until [ "$(q "select count(*) from workflow_steps where run_id = '$RUN' and name = 'provision workspace' and tries >= 1")" -ge 1 ]; do sleep 0.2; done
snapshot 02-first-provisioning-failure

until [ "$(q "select count(*) from side_effects where run_id = '$RUN' and step = 'build welcome pack'")" -ge 1 ]; do sleep 0.2; done
sleep 2
snapshot 03-welcome-pack-running
kill -9 "$WORKER_A"
log "worker A killed with SIGKILL pid=$WORKER_A"
sleep 1
snapshot 04-after-kill

sleep 5
"$BIN" queue:work > "$OUT/worker-b.log" 2>&1 &
WORKER_B=$!
log "worker B started pid=$WORKER_B"

until [ "$(q "select count(*) from side_effects where run_id = '$RUN' and step = 'build welcome pack'")" -ge 2 ]; do sleep 1; done
snapshot 05-welcome-pack-rerun

until q "select status from workflow_runs where id = '$RUN'" | grep -qE 'completed|failed|cancelled'; do sleep 1; done
snapshot 06-finished
"$BIN" workflow:show "$RUN" > "$OUT/workflow-show.txt" 2>&1
"$BIN" workflow:show "$RUN" --json > "$OUT/workflow-show.json" 2>&1
"$BIN" demo:effects "$RUN" > "$OUT/side-effects.txt" 2>&1

kill -TERM "$WORKER_B"
wait "$WORKER_B" 2>/dev/null || true
log "worker B stopped; run status $(q "select status from workflow_runs where id = '$RUN'")"
