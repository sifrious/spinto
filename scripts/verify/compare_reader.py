"""Compare Spinto's reader output for one run with the store's rows and with `workflow:show --json`.

    python3 -I compare_reader.py <reader.json> <rows.jsonl> <cli.json> <rows before.jsonl>

Prints MATCH, MOVED, BLOCKED or MISMATCH on the first line, then what Spinto shows. A match is also a pass of each of
the reader's own evidence checks: the three in CHECKS have to be there, and one that says anything but `pass` isn't one.

It exits 0 on a match, 1 on a mismatch, 77 when nothing disagrees but one of the reader's own checks didn't pass, and
75 when only the rows disagree and they changed while the reader read them, so it's worth reading again.
"""

import json
import sys

CHECKS = ("runtime-agreement", "schema", "observations")


def lines(path):
    return [json.loads(line) for line in open(path) if line.strip()]


def end(code, *said):
    print("\n".join(said))
    sys.exit(code)


try:
    detail = json.load(open(sys.argv[1]))
except ValueError as error:
    end(1, "MISMATCH", f"the reader's answer isn't JSON: {error}")
rows, before = lines(sys.argv[2]), lines(sys.argv[4])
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

evidence = detail.get("evidence", [])
failed = [f"the reader's own check {check['id']!r} failed: {check['detail']}" for check in evidence if check["outcome"] == "fail"]
blocked = [f"the reader's own check {check['id']!r} is {check['outcome']}: {check['detail']}" for check in evidence if check["outcome"] not in ("pass", "fail")]
blocked += [f"the reader's answer has no check {name!r}" for name in CHECKS if name not in {check["id"] for check in evidence}]

current = detail["run"]["currentEntry"]
summary = (
    f"status {detail['run']['statusRaw']}, activity {detail['run']['activity']}, "
    f"frontier {detail['graph']['frontier']['kind']}, "
    f"current entry {current.get('value', {}).get('name', current['state'])}, "
    f"{len(entries)} entries, evidence {', '.join(f'{c['id']}={c['outcome']}' for c in evidence)}"
)

if problems and not failed and not blocked and rows != before:
    end(75, "MOVED: the rows changed during this read", *problems, summary)
if problems or failed:
    end(1, "MISMATCH", *problems, *failed, *blocked, summary)
if blocked:
    end(77, "BLOCKED", *blocked, summary)
print(f"MATCH: {summary}")
