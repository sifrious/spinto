#!/usr/bin/env bash
# Kills a real queue worker with SIGKILL in the middle of a durable workflow step, starts another,
# and records what the runtime persisted at every stage, ending with a verdict line. The run fails
# provisioning twice on purpose first, so the snapshots also show retries and backoff.
#
# Needs the example app's database migrated (`laravel migrate` in examples/onboarding) and cargo.
# Every wait has a time limit, and every worker is stopped on exit, even after a failure.
#
#   scripts/verify/worker-interruption.sh <evidence-dir>
set -uo pipefail

OUT="${1:?usage: worker-interruption.sh <evidence-dir>}"
# shellcheck source=scripts/verify/lib.sh
source "$(dirname "$0")/lib.sh"

build_binary
: > "$OUT/verdicts.txt"

interrupted_step() {
  start_worker worker-a
  local a=$WORKER
  start_run --failures 2 --pack-seconds 30 --cooling-off 10 --retry-backoff 5 || return 1

  wait_until "the run waits for approval" 60 waiting_for_token "$RUN" || return 1
  snapshot 01-waiting-for-approval

  "$BIN" demo:approve "$CUSTOMER" >> "$DIR/commands.log" 2>&1
  log "approval delivered"

  wait_until "the first provisioning attempt fails" 60 provisioning_tried "$RUN" || return 1
  snapshot 02-first-provisioning-failure

  wait_until "the welcome pack is being built" 120 effects_at_least "$RUN" "build welcome pack" 1 || return 1
  sleep 2
  snapshot 03-welcome-pack-running
  stop_worker "$a" KILL
  snapshot 04-after-kill

  sleep 5
  start_worker worker-b
  wait_until "worker B runs the welcome pack again" 180 effects_at_least "$RUN" "build welcome pack" 2 || return 1
  snapshot 05-welcome-pack-rerun

  wait_until "the run finishes" 120 finished "$RUN" || return 1
  snapshot 06-finished
  record_views

  local ran tries
  ran="$(effects "$RUN" "build welcome pack")"
  tries="$(step_tries "$RUN" "build welcome pack")"
  echo "build welcome pack: side effect ran $ran times, the store recorded $tries tries" >> "$DIR/checks.txt"
  expect "the run completed" status_is "$RUN" completed
  expect "provisioning failed twice and succeeded on the third try" test "$(effects "$RUN" "provision workspace")" -eq 3
  expect "the killed step ran again: its side effect ran more often than the store's tries" test "$ran" -gt "$tries"
  expect "the steps before the kill kept their results" test "$(effects "$RUN" "create account")" -eq 1
}

provisioning_tried() { [ "$(step_tries "$1" "provision workspace")" -ge 1 ]; }

run_scenario worker-interruption interrupted_step
grep -q ' PASS ' "$OUT/verdicts.txt"
