#!/usr/bin/env bash
# Tests checks.sh, the recorder release.sh and fresh-host.sh write their verdicts with. Rows here are made up:
# nothing is run but the recorder.
set -uo pipefail
CHECKS="${1:-$(cd "$(dirname "$0")" && pwd)/checks.sh}"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
FAILED=0
expect() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "WRONG $1: expected $3, got $2"; FAILED=1; fi; }

# run <folder> <rows...>: records rows named thing in a new folder and prints passed, ran, the verdict and the exit code.
run() {
  local out="$WORK/$1"; shift
  (
    OUT="$out" SHA=none APPLICATION=
    source "$CHECKS" 2>/dev/null
    local row
    for row in "$@"; do record thing live "$row" 1 "" "" "" 2>/dev/null; done
    local passed=no ran=no
    passed thing && passed=yes
    ran thing && ran=yes
    finish_checks > /dev/null 2>&1
    echo "$passed $ran $? $(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["verdict"])' "$out/summary.json")"
  )
}

expect "a check that passed"                 "$(run one pass)"          "yes yes 0 pass"
expect "a failure before a pass"             "$(run two fail pass)"     "no yes 1 fail"
expect "a failure after a pass"              "$(run three pass fail)"   "no yes 1 fail"
expect "a block before a pass"               "$(run four blocked pass)" "no no 2 incomplete"
expect "a block after a pass"                "$(run five pass blocked)" "no no 2 incomplete"
expect "a check left out before a pass"      "$(run six notRun pass)"   "no no 2 incomplete"
expect "a check left out after a pass"       "$(run seven pass notRun)" "no no 2 incomplete"
expect "no check at all"                     "$(run eight)"             "no no 2 incomplete"

# A folder holds one run.
( OUT="$WORK/again" SHA=none APPLICATION=; source "$CHECKS"; record thing live fail 1 "" "" "" 2>/dev/null; finish_checks > /dev/null 2>&1 )
( OUT="$WORK/again" SHA=none APPLICATION=; source "$CHECKS" 2>/dev/null; record thing live pass 1 "" "" "" 2>/dev/null )
expect "a second run in the folder is refused" "$?" "1"
expect "and the first run's rows are there"    "$(grep -c '"status":"fail"' "$WORK/again/checks.jsonl")" "1"

# A run that was killed doesn't leave a verdict.
bash -c "OUT='$WORK/killed'; SHA=none; source '$CHECKS'; record thing live pass 1 '' '' '' 2>/dev/null; kill -KILL \$\$" 2>/dev/null
expect "a run killed halfway says unfinished" "$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["verdict"])' "$WORK/killed/summary.json")" "unfinished"

# A check that is a run of its own.
outer() { ( OUT="$WORK/unused-$RANDOM" SHA=none APPLICATION=; source "$CHECKS" 2>/dev/null; nested "$@" > /dev/null 2>&1; echo $? ); }
inner() { # inner <folder> <name:status...>
  local out="$WORK/$1" row; shift
  ( OUT="$out" SHA=none APPLICATION=; source "$CHECKS" 2>/dev/null
    for row in "$@"; do record "${row%%:*}" live "${row##*:}" 1 "" "" "" 2>/dev/null; done
    finish_checks > /dev/null 2>&1 ); }
inner n-pass a:pass
inner n-fail a:pass b:fail
inner n-blocked a:pass b:blocked
inner n-left a:pass laravel-new:notRun
inner n-other a:pass laravel-new:notRun other:notRun
inner n-both a:pass laravel-new:notRun other:blocked
expect "a nested pass"                                     "$(outer "$WORK/n-pass")"                "0"
expect "a nested failure"                                  "$(outer "$WORK/n-fail")"                "1"
expect "a nested block"                                    "$(outer "$WORK/n-blocked")"             "77"
expect "the expected check left out, when it may be"       "$(outer "$WORK/n-left" laravel-new)"    "0"
expect "the same check, when it may not"                   "$(outer "$WORK/n-left")"                "78"
expect "another check left out beside it"                  "$(outer "$WORK/n-other" laravel-new)"   "78"
expect "another check blocked beside it"                   "$(outer "$WORK/n-both" laravel-new)"    "77"
expect "a nested run that never finished"                  "$(outer "$WORK/killed")"                "1"
expect "a nested run that left no summary"                 "$(outer "$WORK/nothing")"               "1"

[ "$FAILED" = 0 ] && echo "checks.sh holds"
exit "$FAILED"
