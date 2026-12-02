#!/usr/bin/env bash
# Tests what release.sh and fresh-host.sh would say. Nothing of Spinto is built or run, and no database is touched:
# the recorder's rows are made up, and the two scripts run in a throwaway copy with stand-ins for cargo, npm, git,
# psql and the other programs they call. It takes about half a minute.
set -uo pipefail
VERIFY="$(cd "$(dirname "$0")" && pwd -P)"
WORK="$(mktemp -d -t spinto-checks-test)"
WORK="$(cd "$WORK" && pwd -P)"
trap 'rm -rf "$WORK"' EXIT
FAILED=0
expect() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "WRONG $1: expected $3, got $2"; FAILED=1; fi; }
# what <summary.json> <python expression on s, the summary, and r, each check's worst status>
what() {
  python3 -I - "$@" <<'PY'
import json, sys
s = json.load(open(sys.argv[1]))
order, r = ["fail", "blocked", "notRun", "pass"], {}
for row in s.get("checks", []):
    r[row["check"]] = min(r.get(row["check"], "pass"), row["status"], key=order.index)
notes = {row["check"]: row["note"] for row in s.get("checks", []) if row["status"] != "pass"}
print(eval(sys.argv[2]))
PY
}

# --- The recorder

# A repository with one commit, for the recorder to be about.
mkdir "$WORK/repo"
git -C "$WORK/repo" init -q
commit() { git -C "$WORK/repo" -c user.name=test -c user.email=test@example.com commit -q --allow-empty -m "$1"; }
commit one

# recorded <folder> <names> <commands...>: runs the commands with the recorder sourced, for checks with these names,
# and prints its exit code and verdict.
recorded() {
  local out="$WORK/$1" names="$2"
  shift 2
  (
    OUT="$out" REPO="$WORK/repo" REQUIRED="$names"
    source "$VERIFY/checks.sh"
    for command in "$@"; do eval "$command"; done
    finish_checks
  ) > "$out.said" 2>&1
  echo "$? $(what "$out/summary.json" 's["verdict"]')"
}
exits() { return "$1"; }

expect "a check that exits 0 passes"          "$(recorded exit-0 thing 'check thing live true')"        "0 pass"
expect "one that exits 1 fails"               "$(recorded exit-1 thing 'check thing live exits 1')"     "1 fail"
expect "one that exits 2 fails"               "$(recorded exit-2 thing 'check thing live exits 2')"     "1 fail"
expect "one that's killed fails"              "$(recorded exit-137 thing 'check thing live exits 137')" "1 fail"
expect "one that exits 77 is blocked"         "$(recorded exit-77 thing 'check thing live exits 77')"   "2 incomplete"
expect "and its row says blocked"             "$(what "$WORK/exit-77/summary.json" 'r["thing"]')"       "blocked"
expect "one that exits 78 wasn't run"         "$(recorded exit-78 thing 'check thing live exits 78')"   "2 incomplete"
expect "and its row says notRun"              "$(what "$WORK/exit-78/summary.json" 'r["thing"]')"       "notRun"
expect "a program that isn't there fails"     "$(recorded no-program thing 'check thing live /none')"   "1 fail"

rows() { local row; for row in "$@"; do record thing live "$row" 1 "" "" ""; done; passed thing && echo passed; ran thing && echo ran; }
expect "a failure before a pass"              "$(recorded r-1 thing 'rows fail pass')"     "1 fail"
expect "a failure after a pass"               "$(recorded r-2 thing 'rows pass fail')"     "1 fail"
expect "a block before a pass"                "$(recorded r-3 thing 'rows blocked pass')"  "2 incomplete"
expect "a block after a pass"                 "$(recorded r-4 thing 'rows pass blocked')"  "2 incomplete"
expect "a check left out before a pass"       "$(recorded r-5 thing 'rows notRun pass')"   "2 incomplete"
expect "a check left out after a pass"        "$(recorded r-6 thing 'rows pass notRun')"   "2 incomplete"
expect "passed and ran, after two passes"     "$(recorded r-7 thing 'rows pass pass')$(grep -xE 'passed|ran' "$WORK/r-7.said" | paste -sd, -)" "0 passpassed,ran"
expect "only ran, after a failure"            "$(grep -xE 'passed|ran' "$WORK/r-1.said" | paste -sd, -)" "ran"
expect "neither, after a block"               "$(grep -xE 'passed|ran' "$WORK/r-3.said" | paste -sd, -)" ""

expect "a check without a row fails"          "$(recorded gone "thing other" 'check thing live true')"  "1 fail"
expect "and is named"                         "$(what "$WORK/gone/summary.json" 'notes["other"]')"      "it has no result"
expect "a check that isn't in the list fails" "$(recorded extra thing 'check thing live true' 'check other live true')" "1 fail"
expect "a run with no check at all"           "$(recorded none "")"                                     "0 pass"
expect "the tests a check left out may follow it" "$(recorded left thing 'check thing live true' 'skipped thing-left-out live blocked why')" "2 incomplete"

# With ONLY, the others are notRun, however the script gets to them.
expect "ONLY leaves the others out"           "$(ONLY=one recorded only "one two three" 'check one live true' 'check two live true' 'skipped three live blocked why')" "2 incomplete"
expect "and says so in their rows"            "$(what "$WORK/only/summary.json" 'r["one"], r["two"], r["three"], r["same-commit"]')" "('pass', 'notRun', 'notRun', 'pass')"
( OUT="$WORK/typo" REPO="$WORK/repo" REQUIRED="one two" ONLY="on"; source "$VERIFY/checks.sh" ) 2> /dev/null
expect "a name in ONLY that isn't a check is refused" "$?" "1"

# A folder holds one run, whatever is left of it, and never one inside the repository.
refused() { ( OUT="$1" REPO="$WORK/repo" REQUIRED=thing; source "$VERIFY/checks.sh" ) > /dev/null 2>&1; echo $?; }
expect "a folder with a run is refused"       "$(refused "$WORK/r-1")" "1"
expect "and its rows are still there"         "$(grep -c '"status":"fail"' "$WORK/r-1/checks.jsonl")" "1"
mkdir -p "$WORK/older/live/minimal"
expect "a folder with anything in it is refused" "$(refused "$WORK/older")" "1"
expect "a folder in the repository is refused" "$(refused "$WORK/repo/evidence")" "1"

# The commit and the tree.
touch "$WORK/repo/file"
expect "uncommitted changes are refused"      "$(refused "$WORK/dirty")" "1"
rm "$WORK/repo/file"
expect "another commit by the end fails"      "$(recorded moved thing 'check thing live true' 'commit two')" "1 fail"
expect "and a changed file"                   "$(recorded changed thing 'check thing live true' 'touch "$REPO/file"')" "1 fail"
rm "$WORK/repo/file"
expect "and another program under test"       "$(recorded program thing 'check thing live true' 'echo 1 > "$WORK/program-file"; shasum -a 256 "$WORK/program-file" > "$OUT/under-test.sha256"; echo 2 > "$WORK/program-file"')" "1 fail"

# What can't be written down.
expect "a log that can't be written fails"    "$(recorded no-log thing 'mkdir "$OUT/logs/thing.log"' 'check thing live true')" "1 fail"
expect "a row that can't be written ends the run" "$(recorded no-row thing 'chmod a-w "$OUT/checks.jsonl"' 'check thing live exits 1' 'chmod u+w "$OUT/checks.jsonl"')" "1 unfinished"
expect "a last line that isn't text is kept"  "$(recorded bytes thing 'bytes() { printf "a\\377b\\n"; exits 77; }' 'check thing live bytes')" "2 incomplete"
bash -c "OUT='$WORK/killed' REPO='$WORK/repo' REQUIRED=thing; source '$VERIFY/checks.sh'; check thing live true; kill -KILL \$\$" > /dev/null 2>&1 &
wait $! 2> /dev/null
expect "a run killed halfway says unfinished" "$(what "$WORK/killed/summary.json" 's["verdict"]')" "unfinished"

# What a developer has set.
expect "a variable the scripts don't know is gone" \
  "$(RUSTFLAGS=a FORCE_COLOR=1 SPINTO_PAYLOADS=hidden CARGO_INCREMENTAL=0 recorded environment thing 'seen() { echo "note: ${RUSTFLAGS:-}${FORCE_COLOR:-}${SPINTO_PAYLOADS:-}${CARGO_INCREMENTAL:-}"; }' 'check thing static seen')$(what "$WORK/environment/summary.json" '[row["note"] for row in s["checks"]][0]')" "0 pass0"
hidden="$(printf 'can%s' ary)"
URL="postgres://user:$hidden@127.0.0.1/db"
expect "a password in a URL is in no row and no log" \
  "$(POSTGRES="$URL" recorded password thing 'says() { echo "no server at $1"; exits 77; }' 'check thing live says "$POSTGRES"')$(grep -rl "$hidden" "$WORK/password")" "2 incomplete"
expect "and one that reaches another file fails" \
  "$(POSTGRES="$URL" recorded leak thing 'check thing live true' 'echo "$POSTGRES" > "$OUT/other.txt"')" "1 fail"

# A check that is a run of its own: its rows, its verdict, its commit and its exit code have to agree.
outer() { local code="$1"; shift; ( OUT="$(mktemp -d "$WORK/outer-XXXXXX")" REPO="$WORK/repo" REQUIRED=; source "$VERIFY/checks.sh"; nested "$code" "$@" > /dev/null 2>&1; echo $? ) 2> /dev/null; }
inner() { # inner <folder> <name:status...>
  local folder="$1" names="" commands=() row
  shift
  for row in "$@"; do names="$names ${row%%:*}"; commands+=("record ${row%%:*} live ${row##*:} 1 '' '' ''"); done
  recorded "$folder" "$names" "${commands[@]}" > /dev/null
}
inner n-pass a:pass
inner n-fail a:pass b:fail
inner n-blocked a:pass b:blocked
inner n-left a:pass laravel-new:notRun
inner n-other a:pass laravel-new:notRun other:notRun
inner n-both a:pass laravel-new:notRun other:blocked
inner n-not-allowed a:pass laravel-new:blocked
expect "a nested pass"                                     "$(outer 0 "$WORK/n-pass")"                    "0"
expect "a nested failure"                                  "$(outer 1 "$WORK/n-fail")"                    "1"
expect "a nested block"                                    "$(outer 2 "$WORK/n-blocked")"                 "77"
expect "the expected check left out, when it may be"       "$(outer 2 "$WORK/n-left" laravel-new)"        "0"
expect "the same check, when it may not"                   "$(outer 2 "$WORK/n-left")"                    "78"
expect "the check that may be left out, blocked"           "$(outer 2 "$WORK/n-not-allowed" laravel-new)" "77"
expect "another check left out beside it"                  "$(outer 2 "$WORK/n-other" laravel-new)"       "78"
expect "another check blocked beside it"                   "$(outer 2 "$WORK/n-both" laravel-new)"        "77"
expect "a nested pass whose script failed"                 "$(outer 1 "$WORK/n-pass")"                    "1"
expect "a nested failure whose script says it passed"      "$(outer 0 "$WORK/n-fail")"                    "1"
expect "a nested run that never finished"                  "$(outer 0 "$WORK/killed")"                    "1"
expect "a nested run that left no summary"                 "$(outer 0 "$WORK/nothing")"                   "1"
commit three
expect "a nested run of another commit"                    "$(outer 0 "$WORK/n-pass")"                    "1"

# --- The recovery scripts: what the reader said at each snapshot, and the suite's verdict

mkdir -p "$WORK/recovery/examples/onboarding" "$WORK/recovery/bin"
cp -R "$VERIFY/.." "$WORK/recovery/scripts"
cat > "$WORK/recovery/bin/app" <<'S'
#!/bin/bash
# One answer of the reader for each snapshot: match, blocked, mismatch or check-blocked.
case "$1" in
  demo:reader)
    answer="$(cat "$ANSWER")" status=completed evidence=""
    [ "$answer" = blocked ] && { echo "can't read" >&2; exit 1; }
    [ "$answer" = mismatch ] && status=failed
    [ "$answer" = check-blocked ] && evidence='{"id":"runtime-agreement","outcome":"blocked","detail":"why"}'
    echo "{\"run\":{\"statusRaw\":\"$status\",\"activity\":\"a\",\"currentEntry\":{\"state\":\"none\"}},\"entries\":[],\"graph\":{\"frontier\":{\"kind\":\"none\"}},\"evidence\":[$evidence]}" ;;
  workflow:show) echo '{"status":"completed","steps":[]}' ;;
esac
S
chmod +x "$WORK/recovery/bin/app"
# suite <how many scenarios there should be> <the reader's answers in each scenario...>
suite() {
  local wanted="$1" out
  shift
  out="$(mktemp -d "$WORK/suite-XXXXXX")"
  (
    export DATABASE_URL=none ANSWER="$out/answer" OUT="$out"
    source "$WORK/recovery/scripts/verify/lib.sh"
    q() { case "$1" in *workflow_runs*) echo '{"status":"completed"}' ;; esac; }
    BIN="$WORK/recovery/bin/app"
    : > "$OUT/verdicts.txt"
    scenario() { RUN=r; local answer; for answer in $ANSWERS; do echo "$answer" > "$ANSWER"; compare_reader "$answer"; done; expect "it holds" "${HOLDS:-true}"; }
    for ANSWERS in "$@"; do run_scenario "one" scenario; done
    finish_suite "$wanted"
  ) > "$out/said" 2>&1
  echo "$? $(tail -1 "$out/said")"
}
expect "the reader matches at every snapshot"       "$(suite 1 "match match match")"                 "0 SUITE PASS 1/1"
expect "blocked, then a match"                      "$(suite 1 "blocked match")"                     "77 SUITE BLOCKED 0/1"
expect "a match, then blocked"                      "$(suite 1 "match blocked")"                     "77 SUITE BLOCKED 0/1"
expect "a mismatch, then a match"                   "$(suite 1 "mismatch match")"                    "1 SUITE FAIL 0/1"
expect "a mismatch, then blocked"                   "$(suite 1 "mismatch blocked")"                  "1 SUITE FAIL 0/1"
expect "the reader's own check is blocked"          "$(suite 1 "check-blocked match")"               "77 SUITE BLOCKED 0/1"
expect "the reader was never compared"              "$(suite 1 "")"                                  "77 SUITE BLOCKED 0/1"
expect "an expectation that doesn't hold"           "$(HOLDS=false suite 1 "match")"                 "1 SUITE FAIL 0/1"
expect "one blocked scenario of two"                "$(suite 2 "blocked" "match")"                   "77 SUITE BLOCKED 1/2"
expect "a scenario without a verdict"               "$(suite 2 "match")"                             "1 SUITE FAIL 1/2"
expect "no scenario at all"                         "$(suite 0)"                                     "1 SUITE FAIL 0/0"

# --- release.sh and fresh-host.sh, with stand-ins

# One program stands in for all of them, under the name it was started by. $BOX/fates holds lines of `<pattern>=<what>`:
# a call that matches exits with <what>, when that's a number, or answers with it.
cat > "$WORK/stand-in" <<'S'
#!/bin/bash
case "$0" in
  /*) BOX="${0%/bin/*}" BOX="${BOX%/repo/*}" ;;
  *) BOX="${PWD%/repo*}" ;;
esac
name="${0#"$BOX"/}"
name="${name#bin/}" name="${name#repo/}"
call="${name/target\/debug\/onboarding/app} $*"
what=""
while IFS= read -r line; do
  if [[ "$call" =~ ^${line%=*}$ ]]; then what="${line##*=}"; break; fi
done < "$BOX/fates"
case "$what" in "" | *[!0-9]*) ;; *) echo "stand-in: $call"; exit "$what" ;; esac
case "$call" in
  "cargo package"*--list*) printf '%s\n' dist/app.js dist/app.css dist/THIRD-PARTY-NOTICES.md LICENSE.md README.md build.rs src/lib.rs $what ;;
  "cargo test"*--ignored*)
    file="$(sed -E 's/.*--test ([a-z_]+).*/\1/' <<< "$call")" tests=0
    [ -n "$what" ] || tests="$(grep -c '#\[ignore' "$BOX/repo/tests/$file.rs")"
    echo "test result: ok. $tests passed" ;;
  "git -C "*" status --porcelain") [ -z "$what" ] || echo " M $what" ;;
  "git "*"^{commit}") echo "${what:-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb}" ;;
  "git "*rev-parse*) echo aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa ;;
  "psql "*rolcreatedb*) echo t ;;
  "psql "*md5*) echo "table 1 abc" ;;
  "psql "*) echo 1 ;;
  "laravel --version") echo "${what:-Laravel CLI 1.0.0}" ;;
  "npx playwright"*)
    mkdir -p "$SPINTO_EVIDENCE"
    echo '{"violations":[]}' > "$SPINTO_EVIDENCE/a.axe.json"
    python3 -I - "$PLAYWRIGHT_JSON_OUTPUT_FILE" "${what:-none}" <<'PY'
import json, sys
kind = sys.argv[2]
stats = {"expected": 0 if kind == "empty" else 2, "skipped": int(kind == "skipped"), "unexpected": 0, "flaky": int(kind == "flaky")}
spec = {"title": "a page at 390px", "tests": [{"status": kind}]}
json.dump({"suites": [{"specs": [], "suites": [{"specs": [spec]}]}], "errors": [], "stats": stats}, open(sys.argv[1], "w"))
PY
    ;;
  "app migrate"*)
    case "$DATABASE_URL" in sqlite:*) python3 -I - "$DATABASE_URL" ;; esac <<'PY'
import re, sqlite3, sys
database = sqlite3.connect(re.sub(r"^sqlite:(//)?", "", sys.argv[1]).split("?")[0])
database.executescript("""create table workflow_runs(id, status); create table job_batches(id, pending_jobs, failed_jobs);
insert into workflow_runs values ('00000000-0000-0000-0000-000000000001', 'completed');
insert into job_batches values ('00000000-0000-0000-0000-000000000002', 1, 1);""")
PY
    ;;
  "app queue:work"* | "app serve"*) exec sleep 600 ;;
  "app demo:start"*) echo "run 00000000-0000-0000-0000-000000000001 for customer 1" ;;
  "app demo:batch"*) echo "batch 00000000-0000-0000-0000-000000000002" ;;
  "app demo:approve"*) echo "Delivered the decision" ;;
esac
S
chmod +x "$WORK/stand-in"

# sandbox <folder>: a copy of the scripts that reaches no real program but bash, python3, perl and the like.
sandbox() {
  local box="$WORK/$1" name
  mkdir -p "$box/repo/tests" "$box/repo/docs/compatibility" "$box/repo/examples/onboarding" "$box/repo/target/debug" "$box/bin"
  cp -R "$VERIFY/.." "$box/repo/scripts"
  cp "$VERIFY"/../../tests/*.rs "$box/repo/tests/"
  cp "$VERIFY/../../Cargo.lock" "$VERIFY/../../package-lock.json" "$box/repo/"
  cp "$VERIFY/../../docs/compatibility/laravel-rust.md" "$box/repo/docs/compatibility/"
  for name in cargo npm npx node psql createdb dropdb curl git laravel host; do ln -s "$WORK/stand-in" "$box/bin/$name"; done
  # The scripts the gate calls that start real programs, and this test itself.
  for name in scripts/verify/recovery-suite.sh scripts/demo/launch.sh scripts/verify/checks_test.sh target/debug/onboarding; do
    ln -sf "$WORK/stand-in" "$box/repo/$name"
  done
  for name in compare_surfaces mcp_sweep audit since_release; do : > "$box/repo/scripts/verify/$name.py"; done
  # fresh-host.sh keeps its recorder, its first checks and its steps. What a step runs is a stand-in.
  python3 -I - "$box" <<'PY'
import sys
box = sys.argv[1]
path = f"{box}/repo/scripts/verify/fresh-host.sh"
head, tail = open(path).read().split("# One step after another: the first that doesn't pass blocks the rest.")
steps = ["clone", "minimal_host", "add_spinto", "install", "work", "browse"]
stubs = "\n".join(f'{step}() ( "{box}/bin/host" {step} "$@"; )' for step in steps)
open(path, "w").write(head.replace('  "$cli" new spinto-host --rust --no-interaction\n  mv spinto-host "$HOST_DIR"\n', "") + stubs + "\n# One step" + tail)
PY
}

# gate <name> <fates...>: runs release.sh in a sandbox of its own, in the background.
gate() {
  local name="$1"
  shift
  sandbox "$name"
  printf '%s\n' "$@" > "$WORK/$name/fates"
  ( PATH="$WORK/$name/bin:$PATH" "$WORK/$name/repo/scripts/verify/release.sh" "$WORK/$name/out" > "$WORK/$name/said" 2>&1; echo $? > "$WORK/$name/exit" ) &
}
gate g-pass
gate g-words 'npx vitest.*=1' 'scripts/verify/recovery-suite.sh.*=77' 'laravel --version=Laravel Installer 5' 'host browse rollback.*=1' 'npx playwright test --project app.*=skipped' 'npx playwright test --project preview.*=flaky'
gate g-build 'cargo build.*=1' 'cargo package.*--list=.env' 
gate g-tests 'cargo test .*--test reader_postgres.*=none' 'npx playwright test --project exports.*=empty' 'git .*v0.1.0.*=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
gate g-dirty 'git .* status --porcelain=src/lib.rs'
wait

saw() { what "$WORK/$1/out/summary.json" "$2"; }
expect "every stand-in is fine: exit code and verdict" "$(cat "$WORK/g-pass/exit") $(saw g-pass 's["verdict"]')" "0 pass"
expect "with a row for every check there is"           "$(saw g-pass 'len(r) == len(set(r)) and {"real-mcp_runtime", "recovery", "minimal-host", "same-commit", "audit-example"} <= set(r)')" "True"

expect "a failure decides the exit code and verdict"   "$(cat "$WORK/g-words/exit") $(saw g-words 's["verdict"], r["vitest"]')" "1 ('fail', 'fail')"
expect "another program called laravel isn't the Laravel CLI" "$(saw g-words 'r["laravel-new"]')" "blocked"
expect "a step of fresh-host.sh that fails is the check's failure" "$(saw g-words 'r["minimal-host"]')" "fail"
expect "and blocks the steps after it, which never ran" "$(what "$WORK/g-words/out/live/minimal/summary.json" 'r["rollback-browse"], r["rollback-run"]')" "('fail', 'pass')"
expect "a blocked recovery suite is a blocked check"   "$(saw g-words 'r["recovery"]')" "blocked"
expect "browser tests that skipped themselves are named" "$(saw g-words 'r["app"], notes["app-left-out"]')" "('pass', '1 tests had nothing to look at: a page')"
expect "one that needed a second try is in the note"   "$(saw g-words '[row["note"] for row in s["checks"] if row["check"] == "preview"]')" "['1 of 3 passed on a second try: a page']"

expect "what needs the build is blocked without it"    "$(saw g-build 'r["build"], r["test"], r["real-mcp_runtime"], r["recovery"], r["sqlite"], r["demo"], r["app"]')" "('fail', 'blocked', 'blocked', 'blocked', 'blocked', 'blocked', 'blocked')"
expect "a file the package shouldn't hold fails"       "$(saw g-build 'r["package"]')" "fail"

expect "and so is what needs those"                    "$(saw g-build 'r["app-axe"], r["read-only"]')" "('blocked', 'blocked')"
expect "ignored tests that don't run fail"             "$(saw g-tests 'r["real-reader_postgres"], r["real-mcp_runtime"]')" "('fail', 'pass')"
expect "a project without a test fails"                "$(saw g-tests 'r["exports"]')" "fail"
expect "an upgrade from the commit itself is blocked"  "$(saw g-tests 'r["minimal-host"], r["laravel-new"]')" "('blocked', 'blocked')"

expect "uncommitted changes stop it before a check"    "$(cat "$WORK/g-dirty/exit") $(ls "$WORK/g-dirty/out")" "1 "

[ "$FAILED" = 0 ] && echo "the gate holds"
exit "$FAILED"
