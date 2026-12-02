# shellcheck shell=bash
# Records what each check did. Source it after setting OUT to the evidence directory.
#
#   check <name> <evidence> <command...>      runs the command; its output goes to logs/<name>.log
#   skipped <name> <evidence> blocked <why>   something it needs is missing or failed
#   skipped <name> <evidence> notRun <why>    it was left out on purpose
#   finish_checks                             writes summary.json and sets the exit code
#
# <evidence> says what a pass proves: `static` reads the source, `fixture` uses recorded or synthetic
# props, `live` uses a real database, worker or host. A check is never left out of the summary: with ONLY
# set to some names, the others are recorded as notRun.

mkdir -p "$OUT/logs"
OUT="$(cd "$OUT" && pwd)"
: > "$OUT/checks.jsonl"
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
# and the last line it printed says what.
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
    *) status=fail note="exit $code" ;;
  esac
  record "$name" "$evidence" "$status" $((SECONDS - started)) "$(printf '%q ' "$@")" "logs/$name.log" "$note"
  return "$code"
}

skipped() { record "$1" "$2" "$3" 0 "" "" "$4"; }

passed() { grep -q "\"check\":\"$1\",.*\"status\":\"pass\"" "$OUT/checks.jsonl"; }
ran() { grep -qE "\"check\":\"$1\",.*\"status\":\"(pass|fail)\"" "$OUT/checks.jsonl"; }

# summary.json: the commit, the toolchain and every check. Exits 1 when a check failed, 2 when none
# failed but some didn't run.
finish_checks() {
  python3 -I - "$OUT" "$STARTED_AT" "${SHA:-}" "${APPLICATION:-}" <<'PY'
import collections, json, pathlib, sys

out, started, sha = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3]
checks = [json.loads(line) for line in (out / "checks.jsonl").read_text().splitlines()]
counts = collections.Counter(check["status"] for check in checks)
toolchain = out / "toolchain.json"
summary = {
    "commit": sha,
    "startedAt": started,
    **({"application": sys.argv[4]} if sys.argv[4] else {}),
    "toolchain": json.loads(toolchain.read_text()) if toolchain.exists() else None,
    "counts": {status: counts.get(status, 0) for status in ("pass", "fail", "blocked", "notRun")},
    "checks": checks,
}
(out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
print(json.dumps(summary["counts"]))
sys.exit(1 if counts["fail"] else 2 if counts["blocked"] or counts["notRun"] else 0)
PY
}
