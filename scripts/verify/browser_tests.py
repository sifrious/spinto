"""What Playwright's JSON report says of one project's tests.

    python3 -I browser_tests.py <report.json>            exits 1 unless tests ran and all of them passed
    python3 -I browser_tests.py <report.json> skipped    prints which ones skipped themselves, or nothing
"""

import json
import sys

report = json.load(open(sys.argv[1]))
stats = report["stats"]


def titles(suites, status):
    """The titles of the tests with a status, without the width and theme that repeat each one."""
    for suite in suites:
        yield from titles(suite.get("suites", []), status)
        for spec in suite.get("specs", []):
            if any(test["status"] == status for test in spec["tests"]):
                yield spec["title"].split(" at ")[0]


def named(status):
    return ", ".join(sorted(set(titles(report["suites"], status))))


if sys.argv[2:] == ["skipped"]:
    if stats["skipped"]:
        print(f"{stats['skipped']} tests had nothing to look at: {named('skipped')}")
    sys.exit()

ran = stats["expected"] + stats["flaky"]
print(f"{ran} passed, {stats['unexpected']} failed, {stats['skipped']} skipped, {len(report['errors'])} errors")
if stats["unexpected"] or report["errors"] or not ran + stats["skipped"]:
    sys.exit(1)
if stats["flaky"]:
    print(f"note: {stats['flaky']} of {ran} passed on a second try: {named('flaky')}")
