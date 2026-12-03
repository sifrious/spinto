# shellcheck shell=bash
# Records what each check did. Set OUT to the evidence folder, REPO to the checkout and REQUIRED to the names
# of every check there is, then source it, after environment.sh and cleanup.sh and before anything else runs.
#
#   check <name> <evidence> <command...>      runs the command; its output goes to logs/<name>.log
#   skipped <name> <evidence> blocked <why>   something it needs is missing or failed
#   skipped <name> <evidence> notRun <why>    it was left out on purpose
#   passed <name>                             whether every row of the check passed
#   finish_checks                             writes summary.json and sets the exit code
#
# A check's status is its worst row: nothing recorded later can undo a failed, blocked or notRun row. So a
# folder holds one run. To try again, name a new folder. Until the run ends, summary.json says `unfinished`.
#
# A check's command stands before `||`, where bash ignores `set -e`. So each command in a check says itself what
# happens when it fails, such as `|| exit 1`.
#
# <evidence> says what a pass proves: `static` reads the source, `fixture` uses recorded or synthetic
# props, `live` uses a real database, worker or host. A check is never left out of the summary: one in
# REQUIRED without a row fails, and with ONLY set to some names, the others are recorded as notRun.

# From here on, git has no setting, filter, hook or list of ignored files but the repository's own.
plain_git() {
  export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 GIT_ATTR_NOSYSTEM=1 GIT_NO_REPLACE_OBJECTS=1 GIT_CONFIG_COUNT=2 \
    GIT_CONFIG_KEY_0=core.attributesFile GIT_CONFIG_VALUE_0=/dev/null GIT_CONFIG_KEY_1=core.excludesFile GIT_CONFIG_VALUE_1=/dev/null
}
[ -z "${CLONE:-}" ] || plain_git

REPO="$(cd "$REPO" && pwd -P)" || exit 1
mkdir -p "$OUT" && OUT="$(cd "$OUT" && pwd -P)" || exit 1
if [[ "$OUT/" = "$REPO/"* ]]; then
  rmdir "$OUT" 2>/dev/null
  echo "$OUT is inside the repository, and the evidence would change what it's about. Name a folder outside it." >&2
  exit 1
fi
found="$(ls -A "$OUT")" || exit 1
if [ -n "$found" ]; then
  echo "$OUT isn't empty. A run keeps what it finds, so name a new folder." >&2
  exit 1
fi

# What differs from the commit, also what a setting of git hides: untracked files, and files it was told to skip.
changes() {
  git -C "$REPO" status --porcelain --untracked-files=all && git -C "$REPO" ls-files -v | sed -n '/^H /!s/^/hidden from git status: /p'
}

SHA="$(git -C "$REPO" rev-parse HEAD)" && changed="$(changes)" || exit 1
if [ -n "$changed" ]; then
  echo "Commit or remove these first: the evidence names one commit." >&2
  echo "$changed" >&2
  exit 1
fi

# How a run ends is recorded whatever ONLY says.
ENDING=" same-commit clean-evidence "
# shellcheck disable=SC2086
REQUIRED=" $(echo $REQUIRED $ENDING) "
for name in ${ONLY:-}; do
  [[ "$REQUIRED" = *" $name "* ]] || { echo "ONLY names $name, which isn't a check" >&2; exit 1; }
done

# nothing_above <folder>: Cargo, rustup, rustfmt and Clippy also read their settings from every folder above the one they
# work in. One that's there ends the run, and is named. Cargo's home is where it would be read anyway.
nothing_above() {
  local above="$1" name
  while [ -n "$above" ]; do
    above="${above%/*}"
    for name in .cargo/config.toml .cargo/config rust-toolchain.toml rust-toolchain rustfmt.toml .rustfmt.toml clippy.toml .clippy.toml; do
      [ -e "$above/$name" ] && ! [ "$above/$name" -ef "${CARGO_HOME:-${HOME:-}/.cargo}/${name##*/}" ] || continue
      echo "$above/$name would decide what Cargo does below it. Move it, or name another TMPDIR." >&2
      return 1
    done
  done
}

# Makes a clone of the commit in $CLONE, with the files the commit has and no others.
make_clone() (
  plain_git
  # Without the remote, because its branches in the clone are the ones of this checkout.
  git clone -q --template= "$REPO" "$CLONE/spinto" && git -C "$CLONE/spinto" remote remove origin \
    && git -C "$CLONE/spinto" checkout -q --detach "$SHA" && python3 -I "$REPO/scripts/verify/same_files.py" "$CLONE/spinto" "$SHA" >&2
)

# A script that sets OWN_CLONE starts over in a clone: what somebody does to this checkout meanwhile changes nothing a
# check reads. The one that starts there knows its folder by the letters it's handed, which is_own tests.
if [ -n "${OWN_CLONE:-}" ] && [ -z "${CLONE:-}" ]; then
  make_folder release || exit 1
  CLONE="$FOLDER" LETTERS="${FOLDER##*.}"
  trap 'remove_folder release "$LETTERS" "$CLONE"' EXIT
  trap 'exit 130' INT TERM HUP
  nothing_above "$CLONE" && make_clone || exit 1
  # Without this, bash ends when it can't start the script, and doesn't remove the folder.
  shopt -s execfail
  exec "$CLONE/spinto/scripts/verify/$(basename "$0")" "$OUT" "$LETTERS"
  exit 1
fi

mkdir "$OUT/logs" && : > "$OUT/checks.jsonl" || exit 1
printf '{"verdict":"unfinished","commit":"%s"}\n' "$SHA" > "$OUT/summary.json" || exit 1
STARTED_AT="$(date -u +%Y-%m-%dT%H:%M:%SZ)"

# Adds a row: name, evidence, status, seconds, command, log, note. Without its row a check would be missing from
# the verdict, so a row that can't be written ends the run, which then stays unfinished. A password in a URL is
# left out.
record() {
  python3 -I - "$OUT/checks.jsonl" "$@" <<'PY' || { echo "couldn't write the row of $1" >&2; exit 1; }
import json, os, re, sys
fields = [re.sub(r"(://[^:/@\s]*:)[^@\s]+@", r"\1[password]@", os.fsencode(field).decode("utf-8", "replace")) for field in sys.argv[2:]]
row = dict(zip(("check", "evidence", "status", "seconds", "command", "log", "note"), fields))
row["seconds"] = int(row["seconds"])
with open(sys.argv[1], "a") as rows:
    rows.write(json.dumps(row, separators=(",", ":")) + "\n")
PY
  printf '%-8s %-24s %4ss  %s\n' "$3" "$1" "$4" "$7" >&2
}

# Leaves the password in a URL out of a log. The log is written again as a whole, so one that's gone, can't be read or
# was cut by a full disk fails its check.
scrub() {
  python3 -I - "$1" <<'PY'
import os, re, sys
log = open(sys.argv[1], "rb").read()
with open(sys.argv[1] + ".partial", "wb") as scrubbed:
    scrubbed.write(re.sub(rb"(://[^:/@\s]*:)[^@\s]+@", rb"\1[password]@", log))
os.replace(sys.argv[1] + ".partial", sys.argv[1])
PY
}

left_out_by_only() { [ -n "${ONLY:-}" ] && [[ " $ONLY $ENDING" != *" $1 "* ]]; }

# Runs a check. A command that exits 77 found something it needs missing: that's blocked, not a failure,
# and one that exits 78 left something out. The last line it printed says what. One that passes may end with
# a line that starts with `note: `, for something to know about the pass.
check() {
  local name="$1" evidence="$2" started=$SECONDS code=0 status=pass note="" log="$OUT/logs/$1.log"
  shift 2
  if left_out_by_only "$name"; then
    skipped "$name" "$evidence" notRun ""
    return 1
  fi
  if ! : > "$log"; then
    record "$name" "$evidence" fail 0 "$(printf '%q ' "$@")" "" "its log can't be written"
    return 1
  fi
  "$@" >> "$log" 2>&1 || code=$?
  scrub "$log" || code=1
  note="$(tail -1 "$log")"
  case $code in
    0) case "$note" in "note: "*) note="${note#note: }" ;; *) note="" ;; esac ;;
    77) status=blocked ;;
    78) status=notRun ;;
    *) status=fail note="exit $code" ;;
  esac
  record "$name" "$evidence" "$status" $((SECONDS - started)) "$(printf '%q ' "$@")" "logs/$name.log" "$note"
  return "$code"
}

skipped() {
  if left_out_by_only "$1"; then
    record "$1" "$2" notRun 0 "" "" "not in ONLY"
  else
    record "$1" "$2" "$3" 0 "" "" "$4"
  fi
}

rows_of() { grep -F "{\"check\":\"$1\"," "$OUT/checks.jsonl"; }
# every <name> <what each of its rows has>: no when it has no row, and when its rows can't be read.
every() {
  local rows row
  rows="$(rows_of "$1")" || return 1
  while IFS= read -r row; do [[ "$row" =~ $2 ]] || return 1; done <<< "$rows"
}
# yes when the check has rows and every one of them passed; `ran` when each one passed or failed.
passed() { every "$1" '"status":"pass"'; }
ran() { every "$1" '"status":"(pass|fail)"'; }

# The commit, the tree and the program the checks used are the ones they were when the run started.
same_commit() {
  local head changed
  head="$(git -C "$REPO" rev-parse HEAD)" && changed="$(changes)" || return 1
  echo "started at $SHA, ended at $head"
  [ "$head" = "$SHA" ] || return 1
  [ -z "$changed" ] || { echo "$changed"; return 1; }
  # In a clone of this run's own, by what's in the files too.
  [ -z "${CLONE:-}" ] || python3 -I "$REPO/scripts/verify/same_files.py" "$REPO" "$SHA" tracked || return 1
  [ ! -e "$OUT/under-test.sha256" ] || shasum -a 256 -c "$OUT/under-test.sha256"
}

# No file of the evidence holds the password in POSTGRES or PGPASSWORD, as it's written there, decoded or by itself.
# By itself, a password this repository has in its own files, such as `postgres`, would be in every log.
clean_evidence() {
  python3 -I - "$OUT" "$REPO" <<'PY'
import os, pathlib, re, subprocess, sys, urllib.parse

url = re.match(r"\w+://([^/@]*:([^@]+)@)|.*[?&]password=([^&]+)", os.environ.get("POSTGRES", ""))
written = {part for part in (url.groups() if url else ()) if part} | {os.environ.get("PGPASSWORD", "")} - {""}
secrets = set()
for secret in written | {urllib.parse.unquote(secret) for secret in written}:
    ours = subprocess.run(["git", "-C", sys.argv[2], "grep", "-qF", "-f", "-"], input=os.fsencode(secret)).returncode == 0
    secrets |= set() if ours else {os.fsencode(secret)}
found = [path for path in pathlib.Path(sys.argv[1]).rglob("*") if path.is_file() and any(secret in path.read_bytes() for secret in secrets)]
print("\n".join(f"{path} holds the password of the database server" for path in found) or "none does")
sys.exit(bool(found))
PY
}

# summary.json: the commit, the toolchain, every row and a verdict. Exits 1 when a check failed, 2 when none
# failed but some were blocked or didn't run. A check counts once, by its worst row.
finish_checks() {
  local name
  check same-commit static same_commit
  check clean-evidence static clean_evidence
  for name in $REQUIRED; do
    rows_of "$name" > /dev/null || record "$name" static fail 0 "" "" "it has no result"
  done
  for name in $(grep -oE '^\{"check":"[^"]+"' "$OUT/checks.jsonl" | cut -d'"' -f4 | sort -u); do
    [[ "$REQUIRED" = *" ${name%-left-out} "* ]] || record "$name" static fail 0 "" "" "it isn't in the script's list of checks"
  done

  python3 -I - "$OUT" "$STARTED_AT" "$SHA" "${APPLICATION:-}" <<'PY'
import collections, json, os, pathlib, sys

out, started, sha = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3]
checks = [json.loads(line) for line in (out / "checks.jsonl").read_text().splitlines()]
worst = {}
for check in checks:
    order = ("fail", "blocked", "notRun", "pass")
    worst[check["check"]] = min(worst.get(check["check"], "pass"), check["status"], key=order.index)
counts = collections.Counter(worst.values())
verdict = "fail" if counts["fail"] else "incomplete" if counts["blocked"] or counts["notRun"] or not checks else "pass"
toolchain = out / "toolchain.json"
summary = {
    "commit": sha,
    "verdict": verdict,
    "startedAt": started,
    **({"application": sys.argv[4]} if sys.argv[4] else {}),
    "toolchain": json.loads(toolchain.read_text()) if toolchain.exists() else None,
    "counts": {status: counts.get(status, 0) for status in ("pass", "fail", "blocked", "notRun")},
    "checks": checks,
}
partial = out / "summary.json.tmp"
partial.write_text(json.dumps(summary, indent=2) + "\n")
os.replace(partial, out / "summary.json")
print(json.dumps(summary["counts"]))
sys.exit({"pass": 0, "fail": 1, "incomplete": 2}[verdict])
PY
}

# left_behind <what>, for a script's clean_up: the verdict is already written by then, and something that couldn't be
# removed still counts. It changes clean_up's `code` too.
left_behind() {
  [ "$code" != 0 ] || code=1
  echo "$*" >&2
  python3 -I - "$OUT/summary.json" "$*" <<'PY'
import json, os, sys

path, what = sys.argv[1:]
summary = json.load(open(path))
summary["leftBehind"] = summary.get("leftBehind", []) + [what]
if summary["verdict"] != "unfinished":
    summary["verdict"] = "fail"
with open(path + ".tmp", "w") as partial:
    partial.write(json.dumps(summary, indent=2) + "\n")
os.replace(path + ".tmp", path)
PY
}

# Stops the processes in PIDS and drops the databases in DATABASES. A signal that ends the run may reach a process
# before this does, so then it doesn't matter how that one ended.
clean_up_what_ran() {
  local name
  stop_all >&2 || [ "$code" = 130 ] || left_behind "a process didn't stop the way it should"
  for name in ${DATABASES[@]+"${DATABASES[@]}"}; do
    dropdb --if-exists --maintenance-db "$PG/postgres" "$name" || left_behind "couldn't drop the database $name"
  done
}

# nested <exit code> <folder> [names...]: the result of a check that is a run of its own. 0 when it passed, 1 when
# something in it failed, 77 when something was blocked, 78 when something wasn't run. The names are the only checks
# that may be notRun. A run that didn't finish, was about another commit, or whose exit code isn't its verdict's
# failed. The last line says what decided it.
nested() {
  python3 -I - "$SHA" "$@" <<'PY'
import json, pathlib, sys

sha, code, folder, allowed = sys.argv[1], int(sys.argv[2]), pathlib.Path(sys.argv[3]), set(sys.argv[4:])
codes = {"pass": 0, "fail": 1, "incomplete": 2}


def end(code, why):
    print(why)
    sys.exit(code)


try:
    summary = json.loads((folder / "summary.json").read_text())
except (OSError, ValueError):
    summary = {}
said, rows = summary.get("verdict"), summary.get("checks")
if said not in codes or not rows:
    end(1, f"{folder.name} didn't finish, so it isn't known what it would say")
if summary.get("commit") != sha:
    end(1, f"{folder.name} is about commit {summary.get('commit')}")
if codes[said] != code:
    end(1, f"{folder.name} says {said}, and its script exited {code}")
rows = [row for row in rows if row["status"] != "pass" and not (row["status"] == "notRun" and row["check"] in allowed)]
statuses = {"fail": 1, "blocked": 77, "notRun": 78}
for status in ["fail", *{row["status"] for row in rows} - set(statuses), "blocked", "notRun"]:
    if found := [row for row in rows if row["status"] == status]:
        end(statuses.get(status, 1), "; ".join(f"{row['check']}: {row['note']}" if row["note"] else row["check"] for row in found))
if said == "fail":
    end(1, f"{folder.name} says fail and no row does")
PY
}
