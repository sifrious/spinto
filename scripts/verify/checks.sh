# shellcheck shell=bash
# Records what each check did. Source it after setting OUT to the evidence directory.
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
# <evidence> says what a pass proves: `static` reads the source, `fixture` uses recorded or synthetic
# props, `live` uses a real database, worker or host. A check is never left out of the summary: with ONLY
# set to some names, the others are recorded as notRun.

if [ -e "$OUT/checks.jsonl" ] || [ -e "$OUT/summary.json" ]; then
  echo "$OUT holds an earlier run. Its rows stay as they are: name a new folder." >&2
  exit 1
fi
mkdir -p "$OUT/logs"
OUT="$(cd "$OUT" && pwd)"
: > "$OUT/checks.jsonl"
printf '{"verdict":"unfinished","commit":"%s"}\n' "${SHA:-}" > "$OUT/summary.json"
STARTED_AT="$(date -u +%Y-%m-%dT%H:%M:%SZ)"

# A JSON string on one line.
json() { printf '%s' "$1" | python3 -I -c 'import json,sys; sys.stdout.write(json.dumps(sys.stdin.read()))'; }

record() {
  local name="$1" evidence="$2" status="$3" seconds="$4" command="$5" log="$6" note="$7"
  printf '{"check":%s,"evidence":"%s","status":"%s","seconds":%s,"command":%s,"log":%s,"note":%s}\n' \
    "$(json "$name")" "$evidence" "$status" "$seconds" "$(json "$command")" "$(json "$log")" "$(json "$note")" >> "$OUT/checks.jsonl"
  printf '%-8s %-24s %4ss  %s\n' "$status" "$name" "$seconds" "$note" >&2
}

# Runs a check. A command that exits 77 found something it needs missing: that's blocked, not a failure,
# and one that exits 78 left something out. The last line it printed says what.
check() {
  local name="$1" evidence="$2" started=$SECONDS code=0 status=pass note=""
  shift 2
  if [ -n "${ONLY:-}" ] && [[ " $ONLY " != *" $name "* ]]; then
    skipped "$name" "$evidence" notRun "not in ONLY"
    return 1
  fi
  "$@" > "$OUT/logs/$name.log" 2>&1 || code=$?
  case $code in
    0) ;;
    77) status=blocked note="$(tail -1 "$OUT/logs/$name.log")" ;;
    78) status=notRun note="$(tail -1 "$OUT/logs/$name.log")" ;;
    *) status=fail note="exit $code" ;;
  esac
  record "$name" "$evidence" "$status" $((SECONDS - started)) "$(printf '%q ' "$@")" "logs/$name.log" "$note"
  return "$code"
}

skipped() { record "$1" "$2" "$3" 0 "" "" "$4"; }

rows_of() { grep -F "{\"check\":$(json "$1")," "$OUT/checks.jsonl"; }
# yes when the check has rows and every one of them passed; `ran` when each one passed or failed.
passed() { local rows; rows="$(rows_of "$1")" && ! grep -vq '"status":"pass"' <<< "$rows"; }
ran() { local rows; rows="$(rows_of "$1")" && ! grep -vqE '"status":"(pass|fail)"' <<< "$rows"; }

# summary.json: the commit, the toolchain, every row and a verdict. Exits 1 when a check failed, 2 when none
# failed but some were blocked or didn't run. A check counts once, by its worst row.
finish_checks() {
  python3 -I - "$OUT" "$STARTED_AT" "${SHA:-}" "${APPLICATION:-}" <<'PY'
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

# The result of a check that is a run of its own, from that run's folder: 0 when it passed, 1 when something in
# it failed or it didn't finish, 77 when something was blocked, 78 when something wasn't run. The names after
# the folder are the only checks that may be notRun. The last line says what decided it.
nested() {
  python3 -I - "$@" <<'PY'
import json, pathlib, sys

folder, allowed = pathlib.Path(sys.argv[1]), set(sys.argv[2:])
try:
    summary = json.loads((folder / "summary.json").read_text())
except (OSError, ValueError):
    summary = {}
rows = [row for row in summary.get("checks", []) if row["status"] != "pass" and not (row["status"] == "notRun" and row["check"] in allowed)]
if not summary.get("checks"):
    print(f"{folder.name} didn't finish, so it isn't known what it would say")
    sys.exit(1)
for status, code in (("fail", 1), ("blocked", 77), ("notRun", 78)):
    if found := [row for row in rows if row["status"] == status]:
        print("; ".join(f"{row['check']}: {row['note']}" if row["note"] else row["check"] for row in found))
        sys.exit(code)
PY
}
