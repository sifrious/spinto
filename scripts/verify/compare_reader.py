"""Compare Spinto's reader output for one run with the store's rows and with `workflow:show --json`.

    python3 -I compare_reader.py <reader.json> <rows.jsonl> <cli.json>

Prints MATCH, BLOCKED or MISMATCH on the first line, then what Spinto shows. Exits 1 on a mismatch, and 77 when
nothing disagrees but one of the reader's own evidence checks is blocked.
"""

import json
import sys

detail = json.load(open(sys.argv[1]))
rows = [json.loads(line) for line in open(sys.argv[2]) if line.strip()]
try:
    cli = json.load(open(sys.argv[3]))
except (OSError, ValueError):
    cli = None

run, steps = rows[0], rows[1:]
entries = {(entry["kindRaw"], entry["name"]): entry for entry in detail["entries"]}
problems = []

if detail["run"]["statusRaw"] != run["status"]:
    problems.append(f"run status: reader {detail['run']['statusRaw']!r}, row {run['status']!r}")
for step in steps:
    entry = entries.get((step["kind"], step["name"]))
    if entry is None:
        problems.append(f"{step['kind']} {step['name']!r} is in the rows but not the reader")
        continue
    for field, raw in (("statusRaw", "status"), ("tries", "tries")):
        if entry[field] != step[raw]:
            problems.append(f"{step['name']!r} {raw}: reader {entry[field]!r}, row {step[raw]!r}")
if len(entries) != len(steps):
    problems.append(f"reader shows {len(entries)} entries, the rows have {len(steps)}")

if cli is None:
    problems.append("workflow:show --json gave no JSON")
else:
    if cli["status"] != detail["run"]["statusRaw"]:
        problems.append(f"run status: reader {detail['run']['statusRaw']!r}, workflow:show {cli['status']!r}")
    for step in cli["steps"]:
        entry = entries.get((step["kind"], step["name"]))
        if entry is None:
            problems.append(f"{step['kind']} {step['name']!r} is in workflow:show but not the reader")
            continue
        for field, shown in (("statusRaw", "status"), ("tries", "tries"), ("timedOut", "timed_out")):
            if entry[field] != step[shown]:
                problems.append(f"{step['name']!r} {shown}: reader {entry[field]!r}, workflow:show {step[shown]!r}")

blocked = []
for check in detail.get("evidence", []):
    if check["outcome"] == "fail":
        problems.append(f"the reader's own check {check['id']!r} failed: {check['detail']}")
    elif check["outcome"] == "blocked":
        blocked.append(f"the reader's own check {check['id']!r} is blocked: {check['detail']}")

current = detail["run"]["currentEntry"]
summary = (
    f"status {detail['run']['statusRaw']}, activity {detail['run']['activity']}, "
    f"frontier {detail['graph']['frontier']['kind']}, "
    f"current entry {current.get('value', {}).get('name', current['state'])}, "
    f"{len(entries)} entries, evidence {', '.join(f'{c['id']}={c['outcome']}' for c in detail.get('evidence', []))}"
)

if problems:
    print("MISMATCH")
    print("\n".join(problems))
    print(summary)
    sys.exit(1)

if blocked:
    print("BLOCKED")
    print("\n".join(blocked))
    print(summary)
    sys.exit(77)

print(f"MATCH: {summary}")
