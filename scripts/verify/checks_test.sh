#!/bin/bash -p
# Tests what release.sh and fresh-host.sh would say. Nothing of Spinto is built or run, and no database is touched:
# the recorder's rows are made up, and the two scripts run in a throwaway repository with stand-ins for cargo, npm,
# psql and the other programs they call. Git, curl and the scripts themselves are the real ones. It takes three minutes.
set -uo pipefail
VERIFY="$(cd "$(dirname "$0")" && pwd -P)" || exit 1
source "$VERIFY/environment.sh" || exit 1
source "$VERIFY/cleanup.sh" || exit 1
# What a run of the gate would take from here, and the developer's own settings of git.
unset POSTGRES ONLY LARAVEL_CLI FROM APPLICATION CARGO_TARGET_DIR PGPASSWORD
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
make_folder checks-test || exit 1
WORK="$FOLDER"
trap 'chmod -R u+rwx "$WORK"; remove_folder checks-test "${WORK##*.}" "$WORK"' EXIT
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
# What the commands below may call.
cat > "$WORK/commands" <<S
commit() { git -C "$WORK/repo" -c user.name=test -c user.email=test@example.com commit -q --allow-empty -m "\$1"; }
exits() { return "\$1"; }
rows() { local row; for row in "\$@"; do record thing live "\$row" 1 "" "" ""; done; passed thing && echo passed; ran thing && echo ran; }
S
source "$WORK/commands"
commit one

# recorded <folder> <names> <commands...>: runs the commands with the recorder sourced, for checks with these names,
# and prints its exit code and verdict.
recorded() {
  local out="$WORK/$1" names="$2"
  shift 2
  (
    OUT="$out" REPO="$WORK/repo" REQUIRED="$names"
    source "$VERIFY/checks.sh"
    source "$WORK/commands"
    for command in "$@"; do eval "$command"; done
    finish_checks
  ) > "$out.said" 2>&1
  echo "$? $(what "$out/summary.json" 's["verdict"]')"
}

expect "a check that exits 0 passes"          "$(recorded exit-0 thing 'check thing live true')"        "0 pass"
expect "one that exits 1 fails"               "$(recorded exit-1 thing 'check thing live exits 1')"     "1 fail"
expect "one that exits 2 fails"               "$(recorded exit-2 thing 'check thing live exits 2')"     "1 fail"
expect "one that's killed fails"              "$(recorded exit-137 thing 'check thing live exits 137')" "1 fail"
expect "one that exits 77 is blocked"         "$(recorded exit-77 thing 'check thing live exits 77')"   "2 incomplete"
expect "and its row says blocked"             "$(what "$WORK/exit-77/summary.json" 'r["thing"]')"       "blocked"
expect "one that exits 78 wasn't run"         "$(recorded exit-78 thing 'check thing live exits 78')"   "2 incomplete"
expect "and its row says notRun"              "$(what "$WORK/exit-78/summary.json" 'r["thing"]')"       "notRun"
expect "a program that isn't there fails"     "$(recorded no-program thing 'check thing live /none')"   "1 fail"

expect "a failure before a pass"              "$(recorded r-1 thing 'rows fail pass')"     "1 fail"
expect "a failure after a pass"               "$(recorded r-2 thing 'rows pass fail')"     "1 fail"
expect "a block before a pass"                "$(recorded r-3 thing 'rows blocked pass')"  "2 incomplete"
expect "a block after a pass"                 "$(recorded r-4 thing 'rows pass blocked')"  "2 incomplete"
expect "a check left out before a pass"       "$(recorded r-5 thing 'rows notRun pass')"   "2 incomplete"
expect "a check left out after a pass"        "$(recorded r-6 thing 'rows pass notRun')"   "2 incomplete"
expect "passed and ran, after two passes"     "$(recorded r-7 thing 'rows pass pass')$(grep -xE 'passed|ran' "$WORK/r-7.said" | paste -sd, -)" "0 passpassed,ran"
expect "only ran, after a failure"            "$(grep -xE 'passed|ran' "$WORK/r-1.said" | paste -sd, -)" "ran"
expect "neither, after a block"               "$(grep -xE 'passed|ran' "$WORK/r-3.said" | paste -sd, -)" ""
expect "nor when its rows can't be looked at" "$(recorded r-8 thing 'grep() { case "$1" in -v*) return 2 ;; *) command grep "$@" ;; esac; }' 'rows fail' | cut -c1)$(grep -xE 'passed|ran' "$WORK/r-8.said" | paste -sd, -)" "1ran"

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
mkdir -m 300 "$WORK/unreadable"
expect "and one nobody can look into"         "$(refused "$WORK/unreadable")" "1"
chmod 700 "$WORK/unreadable"
expect "a folder in the repository is refused" "$(refused "$WORK/repo/evidence")" "1"

# same_files.py: what it says of a commit's files after something is done to them.
git init -q "$WORK/same" && ( cd "$WORK/same" && echo a > file && echo b > script && chmod +x script && ln -s file link && echo ignored > .gitignore && git add . && git -c user.name=test -c user.email=test@example.com commit -qm one )
same() { # same <commands> [tracked]
  ( rm -rf "$WORK/same-now" && cp -R "$WORK/same" "$WORK/same-now" && cd "$WORK/same-now" && eval "$1" && python3 -I "$VERIFY/same_files.py" . HEAD ${2:-}; echo $? ) | paste -sd' ' -
}
expect "the files of a commit are the same"   "$(same :)" "4 files, as in the commit 0"
expect "one with another content isn't"       "$(same 'echo c > file')" "not what the commit has: file 1"
expect "one that's gone isn't, and a link that goes elsewhere" "$(same 'rm file; ln -sf script link')" "not what the commit has: file not what the commit has: link 1"
expect "nor one that became a program"        "$(same 'chmod +x file')" "not what the commit has: file 1"
expect "a file more isn't, also an ignored one" "$(same 'echo c > ignored')" "not in the commit: ignored 1"
expect "but beside what a build wrote it is"  "$(same 'echo c > ignored' tracked) $(same 'echo c > file' tracked)" "4 files, as in the commit 0 not what the commit has: file 1"

# The commit and the tree.
touch "$WORK/repo/file"
expect "uncommitted changes are refused"      "$(refused "$WORK/dirty")" "1"
git -C "$WORK/repo" config status.showUntrackedFiles no
expect "and ones git is set not to show"      "$(refused "$WORK/dirty-hidden")" "1"
git -C "$WORK/repo" config --unset status.showUntrackedFiles
git -C "$WORK/repo" add file && commit two && git -C "$WORK/repo" update-index --assume-unchanged file && echo changed > "$WORK/repo/file"
expect "and one git was told not to look at"  "$(refused "$WORK/dirty-assumed")" "1"
git -C "$WORK/repo" update-index --no-assume-unchanged file && git -C "$WORK/repo" rm -qf file && commit three
mv "$WORK/repo/.git/index" "$WORK/index" && echo broken > "$WORK/repo/.git/index"
expect "and a tree git can't look at"         "$(refused "$WORK/dirty-unknown")" "1"
mv "$WORK/index" "$WORK/repo/.git/index"
expect "another commit by the end fails"      "$(recorded moved thing 'check thing live true' 'commit six')" "1 fail"
expect "and a changed file"                   "$(recorded changed thing 'check thing live true' 'touch "$REPO/file"')" "1 fail"
rm "$WORK/repo/file"
expect "and another program under test"       "$(recorded program thing 'check thing live true' 'echo 1 > "$WORK/program-file"; shasum -a 256 "$WORK/program-file" > "$OUT/under-test.sha256"; echo 2 > "$WORK/program-file"')" "1 fail"

# What can't be written down.
expect "a log that can't be written fails"    "$(recorded no-log thing 'mkdir "$OUT/logs/thing.log"' 'check thing live true')" "1 fail"
expect "and one that's gone, or can't be read" "$(recorded gone-log thing 'gone() { rm "$OUT/logs/thing.log"; }' 'check thing live gone') $(recorded shut-log thing 'shut() { chmod a-rw "$OUT/logs/thing.log"; }' 'check thing live shut')" "1 fail 1 fail"
expect "a row that can't be written ends the run" "$(recorded no-row thing 'chmod a-w "$OUT/checks.jsonl"' 'check thing live exits 1' 'chmod u+w "$OUT/checks.jsonl"')" "1 unfinished"
expect "a last line that isn't text is kept"  "$(recorded bytes thing 'bytes() { printf "a\\377b\\n"; exits 77; }' 'check thing live bytes')" "2 incomplete"
bash -c "OUT='$WORK/killed' REPO='$WORK/repo' REQUIRED=thing; source '$VERIFY/checks.sh'; check thing live true; kill -KILL \$\$" > /dev/null 2>&1 &
wait $! 2> /dev/null
expect "a run killed halfway says unfinished" "$(what "$WORK/killed/summary.json" 's["verdict"]')" "unfinished"

# What a developer has set. These two start the way release.sh does. The first says whether a name is set, and the second
# has one check, which fails.
cat > "$WORK/sees.sh" <<S
#!/bin/bash -p
source "$VERIFY/environment.sh" || exit 1
[ -z "\${!1+there}" ] || echo "\$1"
S
cat > "$WORK/fails.sh" <<S
#!/bin/bash -p
source "$VERIFY/environment.sh" || exit 1
OUT="\$1" REPO="$WORK/repo" REQUIRED=thing
source "$VERIFY/checks.sh"
check thing live false
python3 -I -c 'import os; print("left:", *sorted(name for name in os.environ if "other" in name))'
finish_checks
S
chmod +x "$WORK/sees.sh" "$WORK/fails.sh"
names="$(cd "$VERIFY" && grep -ohE '\b[A-Za-z_][A-Za-z_0-9]*\+?=' release.sh fresh-host.sh checks.sh cleanup.sh environment.sh | tr -d '+=' | grep -vx IFS | sort -u)"
expect "no name the scripts use is the caller's, one at a time, but what they ask for" \
  "$(for name in $names; do env "$name=x" "$WORK/sees.sh" "$name"; done | paste -sd' ' -)" "APPLICATION CARGO_TARGET_DIR FROM ONLY POSTGRES"
expect "a setting of another tool is gone, and how much Cargo writes isn't" \
  "$(for name in RUSTFLAGS FORCE_COLOR SPINTO_PAYLOADS CARGO_INCREMENTAL; do env "$name=x" "$WORK/sees.sh" "$name"; done)" "CARGO_INCREMENTAL"
false() { :; }
export -f false
echo 'false() { :; }' > "$WORK/defines"
expect "a function of theirs that's called false isn't" "$("$WORK/fails.sh" "$WORK/functions" > /dev/null 2>&1; echo $?)" "1"
expect "nor when it's started with another bash" "$(bash "$WORK/fails.sh" "$WORK/functions-bash" > /dev/null 2>&1; echo $?)" "1"
expect "nor when nothing else is exported"    "$(for name in $(compgen -e); do [ "$name" = PATH ] || unset "$name" 2> /dev/null; done; bash "$WORK/fails.sh" "$WORK/functions-alone" > /dev/null 2>&1; echo $?)" "1"
unset -f false
expect "nor one from BASH_ENV"                "$(BASH_ENV="$WORK/defines" "$WORK/fails.sh" "$WORK/bash-env" > /dev/null 2>&1; echo $?)" "1"
expect "a name bash can't unset is gone"      "$(env an-other=x another=x "$WORK/fails.sh" "$WORK/odd-name" 2> /dev/null | grep left)" "left:"
hidden="$(printf 'can%s' ary%40)"
URL="postgres://user:$hidden@127.0.0.1/db"
expect "a password in a URL is in no row and no log" \
  "$(POSTGRES="$URL" recorded password thing 'says() { echo "no server at $1"; exits 77; }' 'check thing live says "$POSTGRES"')$(grep -rl "$hidden" "$WORK/password")" "2 incomplete"
expect "and one that reaches another file fails" \
  "$(POSTGRES="$URL" recorded leak thing 'check thing live true' 'echo "$POSTGRES" > "$OUT/other.txt"')" "1 fail"
expect "by itself, decoded too"               \
  "$(POSTGRES="$URL" recorded leak-alone thing 'check thing live true' "echo 'it is $hidden' > \"\$OUT/other.txt\"") $(POSTGRES="$URL" recorded leak-decoded thing 'check thing live true' "echo 'it is ${hidden/\%40/@}' > \"\$OUT/other.txt\"")" "1 fail 1 fail"
expect "and the one in PGPASSWORD"            "$(PGPASSWORD="$hidden" recorded leak-pg thing 'check thing live true' 'echo "$PGPASSWORD" > "$OUT/other.txt"')" "1 fail"
echo 'the role postgres' > "$WORK/repo/words" && git -C "$WORK/repo" add words && commit four
expect "but not one this repository says itself" "$(PGPASSWORD=postgres recorded leak-word thing 'check thing live true' 'echo "a postgres server" > "$OUT/other.txt"')" "0 pass"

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
expect "a nested run that left no summary"                 "$(outer 0 "$WORK/nothing") $(outer 1 "$WORK/nothing")" "1 1"
expect "and that's what it says"                           "$(SHA=x; eval "$(sed -n '/^nested() {/,/^}/p' "$VERIFY/checks.sh")"; nested 0 "$WORK/nothing")" "nothing didn't finish, so it isn't known what it would say"
commit five
expect "a nested run of another commit"                    "$(outer 0 "$WORK/n-pass")"                    "1"

# --- What a run removes and stops

# removes <kind> <letters> <folder>: whether it says it did, and whether the folder is still there.
removes() { ( remove_folder "$@" 2> /dev/null && echo "removed" || echo "stays" ); [ ! -e "$3/work" ] || echo "there"; }
mine="$WORK/folders/spinto-release.$$.abcdefghij"
mkdir -p "$WORK/folders/real"
for name in "$mine" "$mine.more" "$WORK/folders/"{"spinto-release.$$.","spinto-release.$$.abc","spinto-release.1.abcdefghij","spinto-release.abcdefghij","spinto-fresh-host.$$.abcdefghij",real}; do
  mkdir -p "$name" && echo mine > "$name/work"
done
ln -s "$WORK/folders/real" "$WORK/folders/spinto-release.$$.linklinkli"
expect "a folder with other letters than the ones handed over stays" "$(removes release klmnopqrst "$mine" | paste -sd' ' -)" "stays there"
expect "and one that's called by no letters"  "$(removes release "" "$WORK/folders/spinto-release.$$." | paste -sd' ' -)" "stays there"
expect "or by too few"                        "$(removes release abc "$WORK/folders/spinto-release.$$.abc" | paste -sd' ' -)" "stays there"
expect "and one of another process"           "$(removes release abcdefghij "$WORK/folders/spinto-release.1.abcdefghij" | paste -sd' ' -)" "stays there"
expect "and one without a process"            "$(removes release abcdefghij "$WORK/folders/spinto-release.abcdefghij" | paste -sd' ' -)" "stays there"
expect "and one of another script"            "$(removes release abcdefghij "$WORK/folders/spinto-fresh-host.$$.abcdefghij" | paste -sd' ' -)" "stays there"
expect "and one whose name goes on"           "$(removes release abcdefghij "$mine.more" | paste -sd' ' -)" "stays there"
expect "and the folder it's in"               "$(removes release abcdefghij "$WORK/folders" | paste -sd' ' -)" "stays"
expect "and a folder in it"                   "$(mkdir "$mine/work-of-mine"; echo mine > "$mine/work-of-mine/work"; removes release abcdefghij "$mine/work-of-mine" | paste -sd' ' -)" "stays there"
expect "and one that isn't a whole path"      "$(cd "$WORK/folders"; removes release abcdefghij "spinto-release.$$.abcdefghij" | paste -sd' ' -)" "stays there"
expect "and a link to somebody's folder"      "$(removes release linklinkli "$WORK/folders/spinto-release.$$.linklinkli" | paste -sd' ' -)" "stays there"
expect "its own goes, and everything beside it is there" \
  "$(removes release abcdefghij "$mine") $(cat "$WORK"/folders/*/work | grep -c mine)" "removed 8"
made="$(make_folder release && echo "$FOLDER")"
expect "a folder it makes is its own"         "$(is_own release "${made##*.}" "$made" && echo yes; removes release "${made##*.}" "$made")" "yes
removed"

# stopped <a bash command> [signal]: how it ended, and whether that's the way it should. The signal comes half a second
# later.
stopped() {
  local code=0
  bash -c "$1" &
  sleep 0.5
  stop $! ${2:+"$2"} > /dev/null 2>&1 || code=1
  echo "$(sed -E 's/, [0-9]+ seconds/, a moment/; s/process [0-9]+ //' <<< "$ENDED") $code"
} 2> /dev/null
expect "a process that's told to stop, and does" "$(stopped 'trap "exit 0" TERM; while :; do sleep 0.1; done')" "ended with status 0, a moment after SIGTERM 0"
expect "one that dies of the signal"          "$(stopped 'exec sleep 60') $(stopped 'exec sleep 60' KILL)" "ended with status 143, a moment after SIGTERM 0 ended with status 137, a moment after SIGKILL 0"
expect "one that fails while it stops"        "$(stopped 'trap "exit 4" TERM; while :; do sleep 0.1; done')" "ended with status 4, a moment after SIGTERM 1"
expect "one that had ended by itself"         "$(stopped 'exit 3') $(stopped 'exit 3' KILL)" "had ended by itself, with status 3 1 had ended by itself, with status 3 1"
expect "also when it says all is well"        "$(stopped 'exit 0')" "had ended by itself, with status 0 1"
expect "all of them, and one had ended"       "$(sleep 60 & PIDS+=($!); bash -c 'exit 3' & PIDS+=($!); sleep 0.5; stop_all > /dev/null; echo "$? ${#PIDS[@]}")" "1 0"

# --- compare_reader.py: the reader's answer against the rows and workflow:show

# compared <what differs, a Python statement>: its exit code and what it says first. `reader`, `rows`, `cli` and `before`
# agree when nothing differs.
compared() {
  local folder
  folder="$(mktemp -d "$WORK/compared-XXXXXX")"
  python3 -I - "$folder" "$1" <<'PY'
import json, pathlib, sys
step = {"kind": "step", "name": "a", "status": "completed", "tries": 2}
rows, before = [{"status": "running"}, dict(step)], [{"status": "running"}, dict(step)]
cli = {"status": "running", "steps": [{**step, "timed_out": False}]}
entry = {"kindRaw": "step", "name": "a", "statusRaw": "completed", "tries": 2, "timedOut": False}
evidence = [{"id": name, "outcome": "pass", "detail": "d"} for name in ("runtime-agreement", "schema", "observations")]
reader = {"run": {"statusRaw": "running", "activity": "a", "currentEntry": {"state": "none"}}, "entries": [entry], "graph": {"frontier": {"kind": "none"}}, "evidence": evidence}
exec(sys.argv[2])
folder = pathlib.Path(sys.argv[1])
for name, value in (("reader", reader), ("cli", cli)):
    (folder / name).write_text(value if isinstance(value, str) else json.dumps(value))
for name, value in (("rows", rows), ("before", before)):
    (folder / name).write_text("".join(json.dumps(row) + "\n" for row in value))
PY
  python3 -I "$VERIFY/compare_reader.py" "$folder/reader" "$folder/rows" "$folder/cli" "$folder/before" > "$folder/said"
  echo "$? $(sed -n -e '1{s/:.*//;p;}' -e 2p "$folder/said" | paste -sd' ' -)"
}
expect "everything agrees"                          "$(compared pass)" "0 MATCH"
expect "the run's status is another than the row's" "$(compared 'rows[0]["status"] = before[0]["status"] = "failed"')" "1 MISMATCH run status: reader 'running', row 'failed'"
expect "a step's status is"                         "$(compared 'rows[1]["status"] = before[1]["status"] = "failed"')" "1 MISMATCH 'a' status: reader 'completed', row 'failed'"
expect "its tries are"                              "$(compared 'rows[1]["tries"] = before[1]["tries"] = 1')" "1 MISMATCH 'a' tries: reader 2, row 1"
expect "a step is in the rows alone"                "$(compared 'rows.append({**step, "name": "b"}); before.append(rows[2])')" "1 MISMATCH step 'b' is in the rows but not the reader"
expect "or in the reader alone"                     "$(compared 'reader["entries"].append({**entry, "name": "b"})')" "1 MISMATCH reader shows 2 entries, the rows have 1"
expect "workflow:show gave no JSON"                 "$(compared 'cli = ""')" "1 MISMATCH workflow:show --json gave no JSON"
expect "its run status is another"                  "$(compared 'cli["status"] = "failed"')" "1 MISMATCH run status: reader 'running', workflow:show 'failed'"
expect "its step's status, tries or timeout is"     "$(compared 'cli["steps"][0]["status"] = "failed"')$(compared 'cli["steps"][0]["tries"] = 1')$(compared 'cli["steps"][0]["timed_out"] = True')" \
  "1 MISMATCH 'a' status: reader 'completed', workflow:show 'failed'1 MISMATCH 'a' tries: reader 2, workflow:show 11 MISMATCH 'a' timed_out: reader False, workflow:show True"
expect "the rows changed, and only they disagree"   "$(compared 'rows[1]["tries"] = 1')" "75 MOVED 'a' tries: reader 2, row 1"

# --- The recovery scripts: what the reader said at each snapshot, and the suite's verdict

mkdir -p "$WORK/recovery/examples/onboarding" "$WORK/recovery/bin"
cp -R "$VERIFY/.." "$WORK/recovery/scripts"
cat > "$WORK/recovery/bin/app" <<'S'
#!/bin/bash
# One answer of the reader for each time it's asked, the first line of $ANSWERS. Once there's none, it agrees.
case "$1" in
  demo:reader)
    answer="$(head -1 "$ANSWERS")" status=completed id=observations outcome=pass
    sed -i.bak 1d "$ANSWERS"
    case "$answer" in
      blocked) echo "can't read" >&2; exit 1 ;;
      mismatch) status=failed ;;
      moved) status=failed; echo moved > "$ANSWERS.rows" ;;
      garbage) echo "not json"; exit ;;
      without) id=another ;;
      check-*) outcome="${answer#check-}" ;;
    esac
    checks='{"id":"runtime-agreement","outcome":"pass","detail":"d"},{"id":"schema","outcome":"pass","detail":"d"}'
    echo "{\"run\":{\"statusRaw\":\"$status\",\"activity\":\"a\",\"currentEntry\":{\"state\":\"none\"}},\"entries\":[],\"graph\":{\"frontier\":{\"kind\":\"none\"}},\"evidence\":[$checks,{\"id\":\"$id\",\"outcome\":\"$outcome\",\"detail\":\"d\"}]}" ;;
  workflow:show) echo '{"status":"completed","steps":[]}' ;;
  queue:work) [ "$FATE" = dies ] && exit 3 || exec sleep 60 ;;
  fails) echo "it went wrong"; exit 4 ;;
esac
S
chmod +x "$WORK/recovery/bin/app"
# suite <how many scenarios there should be> <the reader's answers at each scenario's snapshots, a comma between two
# answers at one snapshot...>
suite() {
  local wanted="$1" out
  shift
  out="$(mktemp -d "$WORK/suite-XXXXXX")"
  (
    export DATABASE_URL=none ANSWERS="$out/answers" OUT="$out" FATE="${FATE:-}"
    source "$WORK/recovery/scripts/verify/lib.sh"
    # The rows change after the reader's read when its answer was `moved`.
    q() { case "$1" in *workflow_runs*) echo "{\"status\":\"completed\"$(sed 's/.*/,"then":"&"/' "$ANSWERS.rows" 2> /dev/null; rm -f "$ANSWERS.rows")}" ;; esac; }
    BIN="$WORK/recovery/bin/app"
    : > "$OUT/verdicts.txt"
    scenario() {
      RUN=r
      local answers
      for answers in $SNAPSHOTS; do tr , '\n' <<< "$answers" > "$ANSWERS"; compare_reader "$answers"; done
      eval "${DOES:-}"
      expect "it holds" "${HOLDS:-true}"
      return "${STOPS:-0}"
    }
    for SNAPSHOTS in "$@"; do run_scenario "one" scenario; done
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
expect "or failed"                                  "$(suite 1 "check-fail match")"                  "1 SUITE FAIL 0/1"
expect "or wasn't run, or says something else"      "$(suite 1 "check-notRun") $(suite 1 "check-unsupported")" "77 SUITE BLOCKED 0/1 77 SUITE BLOCKED 0/1"
expect "or isn't there"                             "$(suite 1 "without")"                           "77 SUITE BLOCKED 0/1"
expect "the same, and the next read would match"    "$(suite 1 "check-blocked,match") $(suite 1 "check-fail,match") $(suite 1 "mismatch,match") $(suite 1 "blocked,match")" \
  "77 SUITE BLOCKED 0/1 1 SUITE FAIL 0/1 1 SUITE FAIL 0/1 77 SUITE BLOCKED 0/1"
expect "an answer that isn't JSON"                  "$(suite 1 "garbage,match")"                     "1 SUITE FAIL 0/1"
expect "the rows moved while the reader read, then a match" "$(suite 1 "moved,match") $(cat "$WORK"/suite-*/one/reader/moved,match.compare.txt | head -1)" \
  "0 SUITE PASS 1/1 MOVED: the rows changed during this read"
expect "the rows moved during every read"           "$(suite 1 "moved,moved,moved,moved,moved")"     "77 SUITE BLOCKED 0/1"
expect "the reader was never compared"              "$(suite 1 "")"                                  "77 SUITE BLOCKED 0/1"
expect "an expectation that doesn't hold"           "$(HOLDS=false suite 1 "match")"                 "1 SUITE FAIL 0/1"
expect "a scenario that stopped early"              "$(STOPS=1 suite 1 "match")"                     "1 SUITE FAIL 0/1"
# What a scenario does besides: with FATE=dies, the worker ends by itself at once.
expect "a worker that's stopped, or killed"         "$(FATE="" DOES='start_worker a; sleep 0.3; stop_worker $WORKER KILL; start_worker b; sleep 0.3; stop_worker $WORKER; start_worker c; sleep 0.3' suite 1 "match")" "0 SUITE PASS 1/1"
expect "one that had ended by itself before its signal" "$(FATE=dies DOES='start_worker a; sleep 0.3; stop_worker $WORKER KILL || true' suite 1 "match") $(grep -ho 'had ended by itself.*' "$WORK"/suite-*/one/verdict.txt)" \
  "1 SUITE FAIL 0/1 had ended by itself, with status 3"
expect "or that nobody stopped"                     "$(FATE=dies DOES='start_worker a; sleep 0.3' suite 1 "match")" "1 SUITE FAIL 0/1"
expect "a command that fails"                       "$(DOES='run fails || true' suite 1 "match") $(grep -ho 'fails exited.*' "$WORK"/suite-*/one/verdict.txt)" "1 SUITE FAIL 0/1 fails exited with 4"
expect "one blocked scenario of two"                "$(suite 2 "blocked" "match")"                   "77 SUITE BLOCKED 1/2"
expect "a scenario without a verdict"               "$(suite 2 "match")"                             "1 SUITE FAIL 1/2"
expect "no scenario at all"                         "$(suite 0)"                                     "1 SUITE FAIL 0/0"

# --- release.sh, fresh-host.sh and the recovery scripts, with stand-ins

# One program stands in for all of them, under the name it was started by. Each sandbox has a TMPDIR of its own, which
# is how the stand-in finds it. Its file `fates` holds lines of `<pattern>=<what>`: a call that matches exits with
# <what>, when that's a number, or does what the word says: after `late`, it does its work and then fails. A call is
# the program, its arguments and the version of the checkout it's about: `npm ci @new`.
cat > "$WORK/stand-in" <<'S'
#!/bin/bash
BOX="${TMPDIR%/tmp}"
name="$(basename "$0")"
case "$name" in onboarding) name=app ;; spinto-host) name=host ;; esac
version="$(cat version ../spinto/version 2> /dev/null | head -1)"
call="$name $* @$version"
what=""
while IFS= read -r line; do
  if [[ "$call" =~ ^${line%=*}$ ]]; then what="${line##*=}"; break; fi
done < "$BOX/fates"
echo "$call" >> "$BOX/calls"
[ -z "${RUSTFLAGS:-}" ] || touch "$BOX/settings"
case "$what" in "" | *[!0-9]*) ;; *) echo "stand-in: $call"; exit "$what" ;; esac
case "$what" in
  nothing) exit ;;
  # The script that's being tested gets a signal.
  stops) kill -TERM "$(cat "$BOX/pid")"; sleep 0.5 ;;
  killed) kill -KILL "$(cat "$BOX/pid")"; sleep 0.5 ;;
  locks) mkdir .git/locked && touch .git/locked/file && chmod a-w .git/locked; exit ;;
  # Git says that nothing has changed, and the file isn't the commit's.
  rewrites) mkdir -p .git/info && git config filter.same.clean 'git cat-file blob HEAD:version' && echo 'version filter=same' > .git/info/attributes
    echo "${version//?/x}" > version; git status --short > "$BOX/status" ;;
  # Somebody works in the checkout the run was started from.
  elsewhere) git -C "$BOX/repo" checkout -q v0.1.0; echo "$(cat version) in ${PWD#"$BOX/"}" > "$BOX/linted"; git -C "$BOX/repo" checkout -q - ;;
esac
case "$call" in
  "cargo build --locked"*) [ "$CARGO_TARGET_DIR" = "$PWD/target" ] && mkdir -p target/debug && ln -sf "$BOX/bin/app" target/debug/onboarding ;;
  "cargo build"*)
    # The application each build is of: the laravel-rust it asks for, and how its migrations are declared.
    asks="$(sed -n 's/^laravel-rust = { version = "=\([^"]*\)".*/\1/p' Cargo.toml)"
    # A crate of the runtime that resolved to another version than the one the application is for.
    [ "$what" != floats ] || perl -0pi -e 's/(name = "laravel-rust-workflow"\nversion = ")[^"]+/${1}9.9.9/' Cargo.lock
    declared=module
    grep -q 'with_migrations(laravel::db::migrations!' src/app.rs 2> /dev/null && declared=expression
    grep -q 'spinto::Spinto::new' src/app.rs 2> /dev/null || declared=without-spinto
    [ -z "$asks" ] || echo "$asks:$declared" >> "$BOX/applications"
    mkdir -p "$CARGO_TARGET_DIR/debug" && cp ../spinto/dist/app.js "$BOX/served.js" && ln -s "$BOX/bin/app" "$CARGO_TARGET_DIR/debug/spinto-host" ;;
  "cargo package"*--list*)
    for file in dist/app.js dist/app.css dist/THIRD-PARTY-NOTICES.md LICENSE.md README.md build.rs src/lib.rs; do
      [ "$what" = "no-$file" ] || echo "$file"
    done
    case "$what" in "" | no-*) ;; *) echo "$what" ;; esac ;;
  "cargo audit"*)
    [ "$what" != finds ] || found='{"package":{"name":"spinto","version":"0.1.0"},"advisory":{"id":"R","title":"t"}}'
    echo "{\"lockfile\":{\"dependency-count\":1},\"vulnerabilities\":{\"list\":[${found:-}]}}" ;;
  "cargo tree"*) echo "$(sed -E 's/.* -p ([a-z]+) .*/\1/' <<< "$call") v0.1.0 (/x)" ;;
  "npm audit"*)
    [ "$what" != finds ] || found='"tailwindcss":{"severity":"high","range":"*","via":[{"title":"t"}]}'
    [[ "$call" = *"--no-offline --registry=https://"* ]] && echo "{\"vulnerabilities\":{${found:-}},\"metadata\":{\"dependencies\":{\"total\":2}}}" ;;
  "cargo test"*--ignored*)
    file="$(sed -E 's/.*--test ([a-z_]+).*/\1/' <<< "$call")" tests=0
    [ -n "$what" ] || tests="$(grep -c '#\[ignore' "tests/$file.rs")"
    echo "test result: ok. $tests passed" ;;
  "npm run build"*)
    mkdir -p dist
    echo "the frontend of $version" | tee dist/app.js > dist/app.css
    printf '## react - 1 (MIT)\n\n## tailwindcss - 1 (MIT)\n' > dist/THIRD-PARTY-NOTICES.md
    case "$what" in touches) echo touched >> README.md ;; adds) echo new > another.md ;; half) rm dist/app.css ;; breaks-git) echo broken > .git/index ;; esac ;;
  "laravel --version"*) echo "${what:-Laravel CLI 1.0.0}" ;;
  "laravel new"*)
    mkdir -p "$2/src" "$2/database/migrations"
    printf '[dependencies]\n' > "$2/Cargo.toml"
    printf 'mod app;\n' > "$2/src/lib.rs"
    [ "$what" = another ] && echo 'another application' > "$2/src/app.rs" || printf 'Application::configure()\n' > "$2/src/app.rs"
    [ "$what" != linked ] || { mv "$2" "$BOX/another-folder" && ln -s "$BOX/another-folder" "$2"; } ;;
  "npx vitest"*)
    [ "$what" != skips ] || more=',{"status":"skipped","fullName":"a page"}'
    echo "{\"testResults\":[{\"assertionResults\":[{\"status\":\"passed\",\"fullName\":\"another\"}${more:-}]}]}" > "$(sed -E 's/.*--outputFile.json=([^ ]+) .*/\1/' <<< "$call")" ;;
  "npx playwright"*)
    mkdir -p "$SPINTO_EVIDENCE"
    case "$what" in violations) violations='{}' ;; esac
    [ "$what" = no-page ] || echo "{\"violations\":[${violations:-}]}" > "$SPINTO_EVIDENCE/a.axe.json"
    python3 -I - "$PLAYWRIGHT_JSON_OUTPUT_FILE" "${what:-none}" <<'PY'
import json, sys
kind = sys.argv[2]
stats = {"expected": 0 if kind == "empty" else 2, "skipped": int(kind == "skipped"), "unexpected": 0, "flaky": int(kind == "flaky")}
spec = {"title": "a page at 390px", "tests": [{"status": kind}]}
json.dump({"suites": [{"specs": [], "suites": [{"specs": [spec]}]}], "errors": [], "stats": stats}, open(sys.argv[1], "w"))
PY
    ;;
  "psql "*rolcreatedb*) echo t ;;
  "psql "*md5*) echo "table 1 $([ "$what" = moves ] && echo "$RANDOM" || echo abc)" ;;
  "psql "*spinto_observations*) if [ "$what" = still ]; then echo 3; else wc -l < "$BOX/calls"; fi ;;
  "psql "*workflow_runs*job_batches*) echo "completed true" ;;
  "psql "*) echo 1 ;;
  "app migrate"*)
    case "$DATABASE_URL" in sqlite:*) python3 -I - "$DATABASE_URL" ;; esac <<'PY'
import re, sqlite3, sys
database = sqlite3.connect(re.sub(r"^sqlite:(//)?", "", sys.argv[1]).split("?")[0])
database.executescript("""create table workflow_runs(id, status); create table job_batches(id, pending_jobs, failed_jobs);
insert into workflow_runs values ('00000000-0000-0000-0000-000000000001', 'completed');
insert into job_batches values ('00000000-0000-0000-0000-000000000002', 1, 1);""")
PY
    ;;
  "app queue:work"* | "host queue:work"*) echo $$ >> "$BOX/started"; exec sleep 600 ;;
  "app demo:start"*) echo "run 00000000-0000-0000-0000-000000000001 for customer 1" ;;
  "app demo:batch"*) echo "batch 00000000-0000-0000-0000-000000000002" ;;
  "app demo:approve"*) echo "Delivered the decision" ;;
  "host verify:start"*) echo "run=r batch=b" ;;
  "app serve"* | "host serve"*) echo $$ >> "$BOX/started"; exec python3 -I "${BOX%/*}/server.py" "$3" "$BOX/served.js" "${what:-none}" ;;
esac
[ "$what" != late ]
S
chmod +x "$WORK/stand-in"
# What an application serves: its JavaScript, pages, and its MCP endpoint's word that the tables are fine.
cat > "$WORK/server.py" <<'S'
import http.server, json, pathlib, sys

port, script, what = int(sys.argv[1]), pathlib.Path(sys.argv[2]), sys.argv[3]
FINE = {"schema": {"outcome": "fail" if what == "tables" else "pass"}, "queues": {"jobHistory": {"state": "value", "value": {"schema": {"outcome": "pass"}}}}}


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *arguments):
        pass

    def answer(self, status, body):
        self.send_response(status)
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.answer(500 if what == "breaks" and "workers" in self.path else 200, (b"another" if what == "another" else script.read_bytes()) if "app.js" in self.path else b"page")

    def do_POST(self):
        self.rfile.read(int(self.headers["Content-Length"]))
        self.answer(200, json.dumps({"result": {"structuredContent": {"result": FINE}}}).encode())


http.server.HTTPServer(("127.0.0.1", port), Handler).serve_forever()
S

# A repository with a release, v0.1.0, and one commit after it. The scripts the gate starts that start real programs,
# and this test itself, are the stand-in.
mkdir -p "$WORK/template/repo/docs" "$WORK/template/repo/tests" "$WORK/template/repo/database/migrations" "$WORK/template/repo/examples/onboarding" "$WORK/template/bin" "$WORK/template/tmp" "$WORK/template/home"
(
  cd "$WORK/template/repo" || exit 1
  cp -R "$VERIFY/.." scripts && cp -R "$VERIFY/../../docs/compatibility" docs/
  cp $(grep -l '#\[ignore' "$VERIFY"/../../tests/*.rs) tests/
  cp "$VERIFY/../../Cargo.lock" "$VERIFY/../../package-lock.json" .
  for name in scripts/verify/recovery-suite.sh scripts/demo/launch.sh scripts/verify/checks_test.sh; do ln -sf "$WORK/stand-in" "$name"; done
  # These two agree, unless the sandbox has a file with their name.
  for name in compare_surfaces mcp_sweep; do
    echo "import os, sys; sys.exit(os.path.exists(os.path.join(os.environ['TMPDIR'], '..', '$name')))" > "scripts/verify/$name.py"
  done
  printf 'dist/\ntarget/\nnode_modules/\n' > .gitignore
  echo old > version
  echo a | tee README.md database/migrations/one.rs > examples/onboarding/keep
  for name in cargo npm npx node psql createdb dropdb laravel app; do ln -s "$WORK/stand-in" "../bin/$name"; done
  git init -q && git symbolic-ref HEAD refs/heads/main && git config user.name test && git config user.email test@example.com
  git add -A && git commit -qm old && git tag v0.1.0
  echo new > version
  git commit -qam new
)

# sandbox <name> <fates...>: a copy of the repository. BEFORE is committed on top of it, and AFTER isn't.
sandbox() {
  local name="$1"
  shift
  cp -R "$WORK/template" "$WORK/$name"
  printf '%s\n' "$@" > "$WORK/$name/fates"
  ( cd "$WORK/$name/repo" && if [ -n "${BEFORE:-}" ]; then eval "$BEFORE" && git add -A && git commit -qm more; fi && eval "${AFTER:-}" )
}
# run_in <name> <script> runs one of the scripts in a sandbox and keeps what it said and its exit code. EXPORTED is what
# else is exported there, and GIT a program that stands in for git. A sandbox whose home/ has settings of git is at home.
EXPORTED=()
run_in() {
  local box="$WORK/$1" home="$HOME"
  [ ! -e "$box/home/.gitconfig" ] || home="$box/home"
  if [ -n "${GIT:-}" ]; then printf '#!/bin/bash\nBOX="%s"\nREAL="%s"\n%s\n' "$box" "$(command -v git)" "$GIT" > "$box/bin/git" && chmod +x "$box/bin/git"; fi
  ( cd "$box/repo" && env ${EXPORTED[@]+"${EXPORTED[@]}"} PATH="$box/bin:$PATH" TMPDIR="$box/tmp" HOME="$home" \
      bash -c 'echo $$ > "$2/pid"; exec "scripts/verify/$1" "$2/out"' - "$2" "$box" > "$box/said" 2>&1; echo $? > "$box/exit" ) 2> /dev/null
}
gate() { sandbox "$@"; run_in "$1" release.sh & }
# host <name> <fates...>: fresh-host.sh alone, with an application an earlier run left in the target directory.
host() {
  sandbox "$@"
  mkdir -p "$WORK/$1/target/debug" && ln -s "$WORK/stand-in" "$WORK/$1/target/debug/spinto-host" && echo "the frontend of new" > "$WORK/$1/served.js"
  CARGO_TARGET_DIR="$WORK/$1/target" run_in "$1" fresh-host.sh &
}
saw() { what "$WORK/$1/out/summary.json" "$2"; }

CARGO_TARGET_DIR="$WORK/another" gate g-pass 'cargo clippy --locked --workspace.*=elsewhere'
gate g-words 'npx vitest.*=1' 'recovery-suite.sh.*=77' 'laravel --version.*=Laravel Installer 5' 'host migrate --force @old=1' 'npx playwright test --project app.*=skipped' 'npx playwright test --project preview.*=flaky' 'npm audit.*=1'
gate g-build 'cargo build --locked.*=1' 'cargo package.*--list.*=.env' 'cargo audit.*=finds'
AFTER='touch ../mcp_sweep' FROM=HEAD gate g-tests 'cargo test .*--test reader_postgres.*=none' 'npx playwright test --project exports.*=empty' 'npx vitest.*=skips' 'npm audit.*=finds'
wait
BEFORE="echo 'no version' > docs/compatibility/laravel-rust.md; echo b > database/migrations/one.rs" AFTER='touch ../compare_surfaces' \
  gate g-rules 'cargo clippy .*--features postgres .*=1' 'cargo package.*--list.*=no-README.md' 'npx playwright test --project app.*=violations' 'npx playwright test --project preview.*=no-page' 'psql .*md5.*=moves'
AFTER='echo c > version' gate g-dirty
wait

# Everything the scripts call by a name of their own is exported, and a setting of Cargo's home is above the clone.
EXPORTED=(APPLICATION=minimal RUSTFLAGS=x CARGO_HOME="$WORK/g-exported/.cargo")
for name in $names; do case " APPLICATION CARGO_TARGET_DIR FROM ONLY POSTGRES " in *" $name "*) ;; *) EXPORTED+=("$name=x") ;; esac; done
AFTER='mkdir ../.cargo && touch ../.cargo/config.toml' ONLY="npm-ci frontend clippy" gate g-exported 'cargo clippy --locked --workspace.*=elsewhere'
host h-exported
EXPORTED=()
# The developer's git has filters, hooks, a template for new repositories and line ends of its own.
AFTER='cd ../home && mkdir -p hooks template/info template/hooks && printf "#!/bin/sh\ntouch hooked\n" | tee hooks/post-checkout template/hooks/post-checkout > hooks/post-merge && chmod +x hooks/* template/hooks/* &&
  echo "*.log" > template/info/exclude && echo "version filter=other" > attributes && mkdir -p .config/git && echo "version text eol=crlf" > .config/git/attributes &&
  printf "[core]\nattributesFile = %s/attributes\nhooksPath = %s/hooks\nautocrlf = true\n[filter \"other\"]\nsmudge = sed s/new/other/\nclean = cat\n[init]\ntemplateDir = %s/template\n" "$PWD" "$PWD" "$PWD" > .gitconfig' \
  GIT='GIT_TEMPLATE_DIR="$BOX/home/template" exec "$REAL" "$@"' ONLY="npm-ci frontend clippy" gate g-git
ONLY="npm-ci vitest" gate g-rewrites 'npx vitest.*=rewrites'
AFTER='mkdir ../.cargo && touch ../.cargo/config.toml' gate g-above
# Somebody commits to the checkout while it's being cloned.
GIT='case "$*" in "clone "*) cd "$BOX/repo" && echo later > version && "$REAL" commit -qam later ;; esac; exec "$REAL" "$@"' ONLY="npm-ci frontend clippy" gate g-later
# The clone gets a file that git doesn't show.
GIT='"$REAL" "$@" || exit; case "$*" in *spinto-release*"checkout "*) mkdir -p "$2/.git/info" && echo extra > "$2/.git/info/exclude" && echo x > "$2/extra" ;; esac' gate g-extra
GIT='case "$*" in "clone "*) kill -TERM "$(cat "$BOX/pid")" ;; esac; exec "$REAL" "$@"' gate g-cloning
wait
gate g-stops 'app demo:start.* 600.*=stops'
ONLY=fmt gate g-killed 'cargo fmt.*=killed'
ONLY="npm-ci postgres real-pagination" gate g-behind 'dropdb.*=1' 'npm ci.*=locks'
# What origin/main means depends on the clone.
AFTER='git update-ref refs/remotes/origin/main v0.1.0' FROM=origin/main ONLY="npm-ci frontend since-release postgres minimal-host" gate g-from
wait
# The run whose worker was killed keeps its lease, and 180 seconds are 2 here.
BEFORE="sed -i.bak 's/utc.\" 180$/utc'\"'\"'\" 2/' scripts/verify/release.sh && rm scripts/verify/release.sh.bak" AFTER='git tag -d v0.1.0 > /dev/null' \
  ONLY="npm-ci frontend build package since-release postgres recovery sqlite demo lapsed-run minimal-host" gate g-more 'app migrate.*=1' 'cargo package --locked --allow-dirty -p spinto @.*=1' 'psql .*leased_until.*=1'
ONLY="npm-ci frontend build postgres sqlite demo lapsed-run" gate g-dies 'app queue:work.*=3'
# A clone that a killed run left, with somebody's work in it and beside it.
left="$(echo "$WORK"/g-killed/tmp/spinto-release.*)"
mkdir "$WORK/g-killed/tmp/spinto-release.mine" && echo mine | tee "$left/work" > "$WORK/g-killed/tmp/spinto-release.mine/work"
: > "$WORK/g-killed/fates"
(
  export ONLY=fmt PATH="$WORK/g-killed/bin:$PATH" TMPDIR="$WORK/g-killed/tmp"
  cd "$left/spinto" && git checkout -q -- . && rm -rf target dist node_modules
  scripts/verify/release.sh "$WORK/g-killed/out-2" "${left##*.}" > "$WORK/g-killed/said-2" 2>&1; echo $? > "$WORK/g-killed/exit-2"
  rm -rf "$WORK/g-killed/out-2"
  scripts/verify/release.sh "$WORK/g-killed/out-2" > "$WORK/g-killed/said-3" 2>&1; echo $? > "$WORK/g-killed/exit-3"
) &
wait
export APPLICATION=minimal
host h-pass
host h-page 'host serve.*=breaks'
host h-program 'cargo build.* @new=nothing'
# This commit locks another laravel-rust line than the release does.
RELINE="perl -0pi -e 's/(name = \"laravel-rust[a-z-]*\"\nversion = \")[^\"]+/\${1}0.1.9/g' Cargo.lock"
BEFORE="$RELINE" host h-cross
BEFORE="$RELINE" host h-cross-floats 'cargo build.* @old=floats'
host h-floats 'cargo build.* @new=floats'
wait

expect "every stand-in is fine: exit code and verdict" "$(cat "$WORK/g-pass/exit") $(saw g-pass 's["verdict"]')" "0 pass"
names="$(sed -n '/^REQUIRED="/,/"$/p' "$VERIFY/release.sh" | sed 's/REQUIRED=//' | tr -d '"')"
expect "with one row for every check in the list"      "$(saw g-pass "sorted(row['check'] for row in s['checks']) == sorted(\"$(echo $names) same-commit clean-evidence\".split())")" "True"
expect "what's done to the checkout meanwhile changes nothing" "$(sed -E 's/[.].*//' "$WORK/g-pass/linted")" "new in tmp/spinto-release"
expect "and nothing is left of the run's own clone"    "$(ls "$WORK/g-pass/tmp")" ""

expect "a failure decides the exit code and verdict"   "$(cat "$WORK/g-words/exit") $(saw g-words 's["verdict"], r["vitest"]')" "1 ('fail', 'fail')"
expect "another program called laravel isn't the Laravel CLI" "$(saw g-words 'r["laravel-new"]')" "blocked"
expect "a step of fresh-host.sh that fails is the check's failure" "$(saw g-words 'r["minimal-host"]')" "fail"
expect "and blocks the steps after it, which never ran" "$(what "$WORK/g-words/out/live/minimal/summary.json" '[r[name] for name in ("install", "install-browse", "upgrade-from", "upgrade-from-run", "upgrade", "rollback-browse")]')" "['pass', 'pass', 'fail', 'blocked', 'blocked', 'blocked']"
expect "a blocked recovery suite is a blocked check"   "$(saw g-words 'r["recovery"]')" "blocked"
expect "browser tests that skipped themselves are named" "$(saw g-words 'r["app"], notes["app-left-out"]')" "('pass', '1 tests had nothing to look at: a page')"
expect "one that needed a second try is in the note"   "$(saw g-words '[row["note"] for row in s["checks"] if row["check"] == "preview"]')" "['1 of 3 passed on a second try: a page']"
expect "advisories that can't be fetched are a block"  "$(saw g-words 'r["audit-crate"], r["audit-workspace"], r["audit-example"]')" "('blocked', 'blocked', 'blocked')"

expect "what needs the build is blocked without it"    "$(saw g-build 'r["build"], r["test"], r["real-mcp_runtime"], r["recovery"], r["sqlite"], r["demo"], r["app"]')" "('fail', 'blocked', 'blocked', 'blocked', 'blocked', 'blocked', 'blocked')"
expect "a file the package shouldn't hold fails"       "$(saw g-build 'r["package"]')" "fail"
expect "an advisory for the crate isn't the example's" "$(saw g-build 'r["audit-crate"], r["audit-workspace"], r["audit-example"]')" "('fail', 'fail', 'pass')"
expect "and so is what needs those"                    "$(saw g-build 'r["app-axe"], r["read-only"]')" "('blocked', 'blocked')"

expect "ignored tests that don't run fail"             "$(saw g-tests 'r["real-reader_postgres"], r["real-mcp_runtime"]')" "('fail', 'pass')"
expect "a project without a test fails"                "$(saw g-tests 'r["exports"]')" "fail"
expect "a unit test that's skipped fails, and is named" "$(saw g-tests 'r["vitest"]') $(grep skipped "$WORK/g-tests/out/logs/vitest.log")" "fail skipped: a page"
expect "an advisory for what the frontend bundles is the crate's" "$(saw g-tests 'r["audit-crate"], r["audit-workspace"], r["audit-example"]')" "('fail', 'fail', 'fail')"
expect "an upgrade from the commit itself is blocked"  "$(saw g-tests 'r["minimal-host"], r["laravel-new"]')" "('blocked', 'blocked')"

expect "a runtime the compatibility table lacks fails" "$(saw g-rules 'r["toolchain"]')" "fail"
expect "and a combination of features that doesn't compile" "$(saw g-rules 'r["clippy"], r["features"]')" "('pass', 'fail')"
expect "and a package without its README"              "$(saw g-rules 'r["package"]')" "fail"
expect "and a migration the release shipped, changed"  "$(saw g-rules 'r["since-release"]')" "fail"
expect "and axe with a violation, or without a page"   "$(saw g-rules 'r["app"], r["app-axe"], r["preview"], r["preview-axe"]')" "('pass', 'fail', 'pass', 'fail')"
expect "and rows that moved"                           "$(saw g-rules 'r["read-only"]')" "fail"

expect "and surfaces that don't agree on SQLite"       "$(saw g-rules 'r["sqlite"]')" "fail"
expect "and MCP tools that don't answer there"         "$(saw g-tests 'r["sqlite"], r["mcp"]')" "('fail', 'fail')"
expect "and a package that doesn't compile by itself"  "$(saw g-more 'r["package"]')" "fail"
expect "and a database that can't be migrated"         "$(saw g-more 'r["recovery"], r["sqlite"]')" "('fail', 'fail')"
expect "and a run that keeps its lease"                "$(saw g-more 'r["demo"], r["lapsed-run"]') $(tail -1 "$WORK/g-more/out/logs/lapsed-run.log" | cut -c1-20)" "('pass', 'fail') not within 2 seconds"
expect "without the release's tag there's nothing to compare with" "$(saw g-more 'r["since-release"], r["minimal-host"]')" "('blocked', 'blocked')"
expect "a worker that ends by itself fails"            "$(saw g-dies 'r["sqlite"], r["lapsed-run"]') $(grep -ho 'ended by itself.*' "$WORK"/g-dies/out/logs/{sqlite,lapsed-run}.log | paste -sd, -)" \
  "('fail', 'fail') ended by itself, with status 3,ended by itself, with status 3"

expect "with every name of the scripts exported, it does the same" "$(cat "$WORK/g-exported/exit") $(saw g-exported 's["counts"]["pass"], s["counts"]["fail"], s.get("application")')$(ls "$WORK/g-exported" | grep settings)" "2 (5, 0, None)"
expect "so does fresh-host.sh"                         "$(cat "$WORK/h-exported/exit") $(saw h-exported 's["verdict"], s["counts"]["pass"]')$(ls "$WORK/h-exported" | grep settings)" "2 ('incomplete', 17)"
expect "and works in its own clone"                    "$(sed -E 's/[.].*//' "$WORK/g-exported/linted")" "new in tmp/spinto-release"
expect "the developer's git changes no file of the clone" "$(cat "$WORK/g-git/exit") $(saw g-git 's["counts"]["pass"], s["counts"]["fail"]') $(grep -c '@other' "$WORK/g-git/calls")" "2 (5, 0) 0"
expect "a setting of Cargo's above the clone ends the run, and is named" "$(cat "$WORK/g-above/exit") $(grep -c "^$WORK/g-above/.cargo/config.toml would" "$WORK/g-above/said") $(ls "$WORK/g-above/out" "$WORK/g-above/tmp" | grep -v :)" "1 1 "
expect "a file that differs, which git doesn't show, is a failure" "$(saw g-rewrites 'r["vitest"], r["same-commit"]')$(cat "$WORK/g-rewrites/status")" "('pass', 'fail')"
expect "a commit that's made while it clones isn't in it" "$(cat "$WORK/g-later/exit") $(saw g-later 's["counts"]["pass"], s["counts"]["fail"]') $(grep -c '@later' "$WORK/g-later/calls")" "2 (5, 0) 0"
expect "a file in the clone that git doesn't show ends the run" "$(cat "$WORK/g-extra/exit") $(grep -c 'not in the commit: extra' "$WORK/g-extra/said")$(ls "$WORK/g-extra/out" "$WORK/g-extra/tmp" | grep -v :)" "1 1"
expect "stopped while it clones, it leaves nothing"    "$(cat "$WORK/g-cloning/exit") $(ls "$WORK/g-cloning/out" "$WORK/g-cloning/tmp" | grep -v :)" "130 "
# databases <name>: how many were made and not dropped. running <name>: how many of its workers and servers still run.
databases() { echo $(($(grep -c '^createdb' "$WORK/$1/calls") - $(grep '^dropdb' "$WORK/$1/calls" | sort -u | grep -c .))); }
running() { local pid count=0; for pid in $(cat "$WORK/$1/started"); do kill -0 "$pid" 2> /dev/null && count=$((count + 1)); done; echo "$count"; }
expect "stopped later, it leaves no database, worker or clone" "$(cat "$WORK/g-stops/exit") $(saw g-stops 's["verdict"]') $(databases g-stops) $(running g-stops) $(ls "$WORK/g-stops/tmp")" "130 unfinished 0 0 "
expect "nor when it ends"                              "$(databases g-pass) $(running g-pass)" "0 0"
expect "a database or a clone it can't remove is a failure" "$(cat "$WORK/g-behind/exit") $(saw g-behind 's["verdict"], len(s["leftBehind"]) == '"$(grep -c '^createdb' "$WORK/g-behind/calls")"' + 1, s["leftBehind"][-1][:17]')" "1 ('fail', True, \"couldn't remove /\")"
expect "a name that isn't a tag is what it is in the checkout" "$(saw g-from 'r["since-release"], r["minimal-host"]') $(head -1 "$WORK/g-from/out/since-release.txt" | cut -c1-12)" "('pass', 'pass') From $(git -C "$WORK/g-from/repo" rev-parse v0.1.0 | cut -c1-7)"
expect "a clone an earlier run left is nobody's own"   "$(cat "$WORK/g-killed/exit" "$WORK/g-killed/exit-2" "$WORK/g-killed/exit-3" | paste -sd' ' -) $(what "$WORK/g-killed/out-2/summary.json" 's["verdict"], r["fmt"]')" "137 1 2 ('incomplete', 'pass')"
expect "and stays, with what's in it and beside it"    "$(cat "$left/work" "$WORK/g-killed/tmp/spinto-release.mine/work" | paste -sd' ' -) $(ls "$WORK/g-killed/tmp" | grep -c .) $(cat "$left/spinto/version")" "mine mine 2 new"

expect "uncommitted changes stop it before a check"    "$(cat "$WORK/g-dirty/exit") $(ls "$WORK/g-dirty/out" "$WORK/g-dirty/tmp" | grep -v :)" "1 "
expect "a test that's committed with .only fails"      "$(grep -c 'forbidOnly: true,\|allowOnly: false,' "$VERIFY/../../playwright.config.ts" "$VERIFY/../../vite.config.ts" | cut -d: -f2 | paste -sd, -)" "1,1"

# fresh-host.sh: a command in the middle of a step that fails, or does nothing, is the step's failure.
host h-npm-ci 'npm ci @old=1'
host h-npm-build 'npm run build @old=1'
host h-npm-late 'npm run build @old=late'
host h-frontend 'npm run build @old=nothing'
host h-half 'npm run build @old=half'
host h-touches 'npm run build @new=touches'
host h-adds 'npm run build @new=adds'
host h-cargo 'cargo build.* @new=1'
host h-cargo-late 'cargo build.* @new=late'
wait
host h-migrate 'host migrate --force @old=1'
host h-served 'host serve.*=another'
host h-tables 'host serve.*=tables'
AFTER='touch ../compare_surfaces; mkdir ../tmp/spinto-fresh-host.mine' host h-surfaces
host h-moves 'psql .*md5.*=moves'
host h-still 'psql .*spinto_observations.*=still'
host h-dies 'host queue:work.*=3'
host h-index 'npm run build @new=breaks-git'
AFTER='mkdir ../.cargo && touch ../.cargo/config.toml' host h-above
wait
export APPLICATION=laravel-new
host h-new 'laravel new.*=1'
host h-new-nothing 'laravel new.*=nothing'
host h-new-other 'laravel new.*=another'
host h-new-linked 'laravel new.*=linked'
host h-start 'host verify:start.*=1'
host h-real
BEFORE="$RELINE" host h-cross-new
wait
unset APPLICATION
# step <name>: the step that failed, and what's changed in the repository under test.
step() { echo "$(saw "$1" '[name for name in r if r[name] == "fail"]')$(git -C "$WORK/$1/repo" status --porcelain)$(ls "$WORK/$1/tmp")"; }
expect "a new application, when nothing fails"         "$(cat "$WORK/h-real/exit") $(saw h-real 's["verdict"], s["counts"]["pass"]')" "0 ('pass', 17)"
expect "a small one, which isn't laravel-new"          "$(cat "$WORK/h-pass/exit") $(saw h-pass 's["verdict"], s["counts"]["pass"], notes')" "2 ('incomplete', 17, {'laravel-new': 'APPLICATION=minimal: the application is one this script writes'})"
RELEASED="$(sed -n '/^name = "laravel-rust"$/{n;s/^version = "\(.*\)"$/\1/p;}' "$VERIFY/../../Cargo.lock")"
# applications <name>: what each build of fresh-host.sh's application asked for, in order.
applications() { paste -sd' ' - < "$WORK/$1/applications"; }
expect "on one line, every release is built into one application" "$(applications h-pass)" "$RELEASED:module $RELEASED:module $RELEASED:module $RELEASED:module"
expect "across lines, the application moves with each release" "$(cat "$WORK/h-cross/exit") $(saw h-cross 's["counts"]["pass"]') $(applications h-cross)" \
  "2 17 0.1.9:expression $RELEASED:module 0.1.9:expression $RELEASED:module"
expect "a release built with another laravel-rust than it was released with fails" "$(step h-cross-floats)" "['upgrade-from']"
expect "and so does the commit"                        "$(step h-floats)"      "['install']"
expect "one that laravel new made isn't moved: the upgrade is blocked, and says why" "$(cat "$WORK/h-cross-new/exit") $(saw h-cross-new 'r["install-browse"], r["upgrade-from"], r["rollback-browse"], "one application can" in notes["upgrade-from"]')" \
  "2 ('pass', 'blocked', 'blocked', True)"
expect "npm ci fails at the release"                   "$(step h-npm-ci)"      "['upgrade-from']"
expect "the release's frontend doesn't build"          "$(step h-npm-build)"   "['upgrade-from']"
expect "the same, after it wrote the files"            "$(step h-npm-late)"    "['upgrade-from']"
expect "nor does it, and npm says it did"              "$(step h-frontend)"    "['upgrade-from']"
expect "only half of it is there, and npm says it's built" "$(step h-half)"    "['upgrade-from']"
expect "the build changes a file of the source"        "$(step h-touches)"     "['install']"
expect "or adds one"                                   "$(step h-adds)"        "['install']"
expect "the commit doesn't compile, and an earlier application is there" "$(step h-cargo)" "['install']"
expect "the same, after it wrote the program"          "$(step h-cargo-late)"  "['install']"
expect "nor does it, and cargo says it did"            "$(step h-program)"     "['install']"
expect "a migration fails at the release"              "$(step h-migrate)"     "['upgrade-from']"
expect "a page that isn't 200"                         "$(step h-page)"        "['install-browse']"
expect "another frontend than the one that was built"  "$(step h-served)"      "['install-browse']"
expect "surfaces that don't agree, and a folder beside its own stays" "$(step h-surfaces)" "['install-browse']spinto-fresh-host.mine"
expect "tables Spinto says aren't right"               "$(step h-tables)"      "['install-browse']"
expect "rows of the runtime that change meanwhile"     "$(step h-moves)"       "['install-browse']"
expect "a worker of which Spinto records nothing"      "$(step h-still)"       "['install-run']"
expect "one that ends by itself"                       "$(step h-dies)"        "['install-run']"
expect "a source git can't look at after the build"    "$(step h-index)"       "['install']"
expect "a setting of Cargo's above its folder ends it" "$(cat "$WORK/h-above/exit") $(saw h-above 's["verdict"]') $(grep -c "^$WORK/h-above/.cargo/config.toml would" "$WORK/h-above/said")$(ls "$WORK/h-above/tmp")" "1 unfinished 1"
expect "a run that doesn't start"                      "$(step h-start)"       "['install-run']"
expect "laravel new fails, and nothing is written anywhere else" "$(step h-new)" "['laravel-new']"
expect "it says it's done, and made nothing"           "$(step h-new-nothing)" "['laravel-new']"
expect "it made an application Spinto can't be added to" "$(step h-new-other)" "['add-spinto']"
expect "it's a link to a folder that isn't this run's" "$(step h-new-linked)$(grep -c spinto "$WORK/h-new-linked/another-folder/Cargo.toml")" "['add-spinto']0"
expect "no check relies on set -e, which does nothing there" "$(grep -lE '^ +set -[a-z]*e' "$VERIFY"/*.sh "$VERIFY"/../demo/*.sh)" ""

# The recovery scripts themselves, with a run that never starts: what they say is their exit code.
for script in recovery-suite worker-interruption; do
  sandbox "$script" 'app demo:start.*=1'
  ( cd "$WORK/recovery" && PATH="$WORK/$script/bin:$PATH" TMPDIR="$WORK/$script/tmp" DATABASE_URL=none SPINTO_VERIFY_BIN="$WORK/$script/bin/app" \
      "scripts/verify/$script.sh" "$WORK/$script/out" > "$WORK/$script/said" 2>&1; echo $? > "$WORK/$script/exit" ) &
done
wait
expect "a suite whose runs never start fails"          "$(cat "$WORK/recovery-suite/exit") $(tail -1 "$WORK/recovery-suite/out/verdicts.txt")" "1 SUITE FAIL 0/5"
expect "and so does the other one"                     "$(cat "$WORK/worker-interruption/exit") $(tail -1 "$WORK/worker-interruption/out/verdicts.txt")" "1 SUITE FAIL 0/1"

[ "$FAILED" = 0 ] && echo "the gate holds"
exit "$FAILED"
