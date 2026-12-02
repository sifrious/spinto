#!/usr/bin/env bash
# Interrupts real queue workers around real durable workflow runs and records what the runtime
# persisted at every stage. Five scenarios, each with its own evidence directory and a verdict line:
#
#   1. killed-mid-step      a worker is killed with SIGKILL inside a step; another finishes the run
#   2. stopped-during-sleep no worker runs while a sleep ends; one started later wakes the run
#   3. stranded-recovered   the run's wake-up job is lost; `workflow:recover` brings it back
#   4. approved-offline     the approval arrives while no worker runs; it is processed on restart
#   5. retried-after-fatal  a run fails for good; `workflow:retry` finishes it once the cause is fixed
#
# Needs the example app's database migrated (`laravel migrate` in examples/onboarding) and cargo.
#
#   scripts/verify/recovery-suite.sh <evidence-dir> [scenario...]
set -uo pipefail

OUT="${1:?usage: recovery-suite.sh <evidence-dir> [scenario...]}"
shift
# shellcheck source=scripts/verify/lib.sh
source "$(dirname "$0")/lib.sh"

build_binary
: > "$OUT/verdicts.txt"

killed_mid_step() {
  start_worker worker-a
  local a=$WORKER
  start_run --failures 0 --pack-seconds 20 --cooling-off 1 --retry-backoff 1 || return 1
  wait_until "the run waits for approval" 60 waiting_for_token "$RUN" || return 1
  "$BIN" demo:approve "$CUSTOMER" >> "$DIR/commands.log" 2>&1
  wait_until "the welcome pack is being built" 60 effects_at_least "$RUN" "build welcome pack" 1 || return 1
  sleep 2
  snapshot 01-inside-the-step
  stop_worker "$a" KILL
  snapshot 02-after-sigkill
  expect "the killed step was not recorded as finished" step_is_unfinished "$RUN" "build welcome pack"

  start_worker worker-b
  wait_until "the step runs again on the new worker" 180 effects_at_least "$RUN" "build welcome pack" 2 || return 1
  snapshot 03-step-rerun
  wait_until "the run finishes" 120 finished "$RUN" || return 1
  snapshot 04-finished
  record_views

  local ran tries
  ran="$(effects "$RUN" "build welcome pack")"
  tries="$(step_tries "$RUN" "build welcome pack")"
  echo "build welcome pack: side effect ran $ran times, the store recorded $tries tries" >> "$DIR/checks.txt"
  expect "the run completed" status_is "$RUN" completed
  expect "the step's side effect ran more often than the store's tries (at least once, not exactly once)" test "$ran" -gt "$tries"
  expect "the steps before it ran once" effects_ran_once "create account" "validate customer"
  expect "the step after it ran once" effects_ran_once "send welcome email"
}

stopped_during_sleep() {
  start_worker worker-a
  local a=$WORKER
  start_run --failures 0 --pack-seconds 1 --cooling-off 15 --retry-backoff 1 || return 1
  wait_until "the run waits for approval" 60 waiting_for_token "$RUN" || return 1
  "$BIN" demo:approve "$CUSTOMER" >> "$DIR/commands.log" 2>&1
  wait_until "the run sleeps" 60 sleeping "$RUN" || return 1
  snapshot 01-sleeping
  stop_worker "$a" TERM

  wait_until "the sleep's wake time passes with no worker" 60 past_wake_at "$RUN" 5 || return 1
  snapshot 02-past-wake-time-no-worker
  expect "nothing advanced the run while no worker ran" status_is "$RUN" waiting
  expect "its wake-up job is due and still queued" test "$(due_jobs_for "$RUN")" -ge 1

  start_worker worker-b
  wait_until "the run finishes" 60 finished "$RUN" || return 1
  snapshot 03-finished
  record_views
  expect "the run completed" status_is "$RUN" completed
  expect "the step after the sleep ran once" effects_ran_once "send welcome email"
}

stranded_recovered() {
  start_worker worker-a
  start_run --failures 0 --pack-seconds 1 --cooling-off 10 --retry-backoff 1 || return 1
  wait_until "the run waits for approval" 60 waiting_for_token "$RUN" || return 1
  "$BIN" demo:approve "$CUSTOMER" >> "$DIR/commands.log" 2>&1
  wait_until "the run sleeps" 60 sleeping "$RUN" || return 1
  snapshot 01-sleeping

  q "select row_to_json(j) from (select * from jobs where payload like '%\"run_id\":\"$RUN\"%') j" > "$DIR/deleted-jobs.jsonl"
  q "delete from jobs where payload like '%\"run_id\":\"$RUN\"%'" > /dev/null
  log "deleted the run's queued jobs, as a cleared queue or a lost delayed job would ($(wc -l < "$DIR/deleted-jobs.jsonl" | tr -d ' ') rows)"
  snapshot 02-wake-up-lost

  wait_until "the sleep's wake time passes by 10s with a worker running" 60 past_wake_at "$RUN" 10 || return 1
  snapshot 03-stranded
  expect "the worker can't advance a run without a job: it is stranded" status_is "$RUN" waiting

  "$BIN" workflow:recover > "$DIR/workflow-recover.txt" 2>&1
  log "workflow:recover: $(tr '\n' ' ' < "$DIR/workflow-recover.txt")"
  wait_until "the run finishes" 60 finished "$RUN" || return 1
  snapshot 04-finished
  record_views
  expect "the run completed after workflow:recover" status_is "$RUN" completed
  expect "workflow:recover woke at least one run" grep -qE 'woken' "$DIR/workflow-recover.txt"
  expect "the step after the sleep ran once" effects_ran_once "send welcome email"
}

approved_offline() {
  start_worker worker-a
  local a=$WORKER
  start_run --failures 0 --pack-seconds 1 --cooling-off 1 --retry-backoff 1 || return 1
  wait_until "the run waits for approval" 60 waiting_for_token "$RUN" || return 1
  snapshot 01-waiting-for-approval
  stop_worker "$a" TERM

  "$BIN" demo:approve "$CUSTOMER" > "$DIR/demo-approve.txt" 2>&1
  log "approval delivered with no worker running: $(tr '\n' ' ' < "$DIR/demo-approve.txt")"
  sleep 5
  snapshot 02-approved-no-worker
  expect "the run didn't advance with no worker" test "$(effects "$RUN" "provision workspace")" -eq 0
  expect "the approval is queued as a job that is due now" test "$(due_jobs_for "$RUN")" -ge 1

  start_worker worker-b
  wait_until "the run finishes" 60 finished "$RUN" || return 1
  snapshot 03-finished
  record_views
  expect "the run completed" status_is "$RUN" completed
  expect "the approval was processed once" effects_ran_once "provision workspace"
}

retried_after_fatal() {
  start_worker worker-a
  start_run --failures 0 --pack-seconds 1 --cooling-off 1 --retry-backoff 1 --fail-hard || return 1
  wait_until "the run waits for approval" 60 waiting_for_token "$RUN" || return 1
  "$BIN" demo:approve "$CUSTOMER" >> "$DIR/commands.log" 2>&1
  wait_until "the run fails" 60 status_is "$RUN" failed || return 1
  snapshot 01-failed-for-good
  expect "the fatal error wasn't retried" test "$(effects "$RUN" "provision workspace")" -eq 1
  expect "the step is out of tries" step_status_is "$RUN" "provision workspace" failed

  "$BIN" demo:reinstate "$CUSTOMER" > "$DIR/demo-reinstate.txt" 2>&1
  "$BIN" workflow:retry "$RUN" > "$DIR/workflow-retry.txt" 2>&1
  log "workflow:retry: $(tr '\n' ' ' < "$DIR/workflow-retry.txt")"
  wait_until "the run finishes" 60 status_is "$RUN" completed || return 1
  snapshot 02-finished
  record_views
  expect "the run completed after workflow:retry" status_is "$RUN" completed
  expect "the retry reran only the failed step" test "$(effects "$RUN" "provision workspace")" -eq 2
  expect "the steps before it kept their results" effects_ran_once "validate customer" "create account" "create billing profile" "reserve subdomain"
}

sleeping() {
  [ "$(q "select count(*) from workflow_steps where run_id = '$1' and kind = 'sleep' and status = 'pending' and wake_at is not null")" -ge 1 ] \
    && status_is "$1" waiting
}

step_is_unfinished() { [ "$(q "select count(*) from workflow_steps where run_id = '$1' and name = '$2' and finished_at is not null")" -eq 0 ]; }

effects_ran_once() {
  local step
  for step in "$@"; do
    [ "$(effects "$RUN" "$step")" -eq 1 ] || return 1
  done
}

SCENARIOS=("$@")
[ "${#SCENARIOS[@]}" -eq 0 ] && SCENARIOS=(killed-mid-step stopped-during-sleep stranded-recovered approved-offline retried-after-fatal)

for scenario in "${SCENARIOS[@]}"; do
  run_scenario "$scenario" "${scenario//-/_}"
done

passed="$(grep -c ' PASS ' "$OUT/verdicts.txt" || true)"
total="$(wc -l < "$OUT/verdicts.txt" | tr -d ' ')"
if [ "$passed" -eq "$total" ]; then
  echo "SUITE PASS $passed/$total" | tee -a "$OUT/verdicts.txt"
else
  echo "SUITE FAIL $passed/$total" | tee -a "$OUT/verdicts.txt"
  exit 1
fi
