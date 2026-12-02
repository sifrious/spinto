#!/usr/bin/env bash
# Puts every state Spinto shows into the example application's database, then serves the
# dashboard until you press Ctrl-C. For screenshots, the launch demo and release review.
#
# What it leaves in the database:
#   - one run in each state from `demo:scenario`: completed after a retry, waiting for approval,
#     sleeping, waiting to retry, failed for good, rejected, cancelled and purged
#   - a batch import with one part that fails for real (`demo:batch`)
#   - a run whose worker is killed in the middle of building the welcome pack. It completes on a
#     second worker, the step ran twice although the runtime counted one try, and its
#     "builds within 10 s" expected behavior fails on a completed run.
#
# Use a database of its own: the script migrates and seeds whatever DATABASE_URL (or the example's
# .env) points at. Every worker it starts is stopped when it exits.
#
#   scripts/demo/launch.sh [evidence-dir]      SERVE=0 skips `serve`; PORT picks its port (8000)
set -uo pipefail

OUT="${1:-$(mktemp -d -t spinto-demo)}"
# shellcheck source=scripts/verify/lib.sh
source "$(dirname "$0")/../verify/lib.sh"
DIR="$OUT"

build_binary

"$BIN" migrate >> "$OUT/commands.log" 2>&1 || { log "migrate failed; see commands.log"; exit 1; }
"$BIN" db:seed | tee "$OUT/login.txt" >&2 || { log "db:seed failed"; exit 1; }

start_worker worker-a
first=$WORKER

log "starting one run in every state"
"$BIN" demo:scenario | tee "$OUT/scenario.txt" >&2 || { log "demo:scenario didn't reach every state"; exit 1; }

log "starting the batch import"
"$BIN" demo:batch | tee "$OUT/batch.txt" >&2 || { log "demo:batch failed"; exit 1; }

log "starting the run whose worker is killed mid-step"
start_run --failures 2 --pack-seconds 20 --cooling-off 5 --retry-backoff 3 || exit 1
wait_until "the run waits for approval" 60 waiting_for_token "$RUN" || exit 1
"$BIN" demo:approve "$CUSTOMER" >> "$OUT/commands.log" 2>&1
wait_until "the welcome pack is being built" 180 effects_at_least "$RUN" "build welcome pack" 1 || exit 1
sleep 2
stop_worker "$first" KILL
sleep 5
start_worker worker-b
wait_until "the run finishes on the second worker" 240 finished "$RUN" || exit 1

log "interrupted run $RUN: status $(run_status "$RUN"), welcome pack ran $(effects "$RUN" "build welcome pack") times, the runtime recorded $(step_tries "$RUN" "build welcome pack") tries"
echo "$RUN" > "$OUT/interrupted-run.txt"

if [ "${SERVE:-1}" = 0 ]; then
  log "done; evidence in $OUT"
  exit 0
fi

log "serving on http://127.0.0.1:${PORT:-8000}/spinto (Ctrl-C stops the server and the worker)"
"$BIN" serve --port "${PORT:-8000}"
