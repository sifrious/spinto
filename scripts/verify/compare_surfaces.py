"""Checks that Spinto's page, its MCP endpoint and the runtime's rows agree on one run and one batch.

    SPINTO_MCP_TOKEN=... python3 -I compare_surfaces.py <base url> <database url> <run id> <batch id>

Reads the rows with `psql`, or with Python's own sqlite3 for a `sqlite://` URL. Prints what each surface
says, and exits 1 when they disagree.
"""
import json, os, re, sqlite3, subprocess, sys, urllib.request

base, database, run_id, batch_id = sys.argv[1].rstrip("/"), sys.argv[2], sys.argv[3], sys.argv[4]


def rows(query):
    if database.startswith("sqlite:"):
        path = re.sub(r"^sqlite:(//)?", "", database).split("?")[0]
        connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
        return [list(row) for row in connection.execute(query)]
    out = subprocess.run(["psql", database, "-v", "ON_ERROR_STOP=1", "-tAF", "\t", "-c", query], check=True, capture_output=True, text=True).stdout
    return [line.split("\t") for line in out.splitlines()]


def page(path):
    with urllib.request.urlopen(f"{base}{path}", timeout=30) as answer:
        html = answer.read().decode()
    return json.loads(re.search(r'<script data-page="app" type="application/json">(.*?)</script>', html, re.S).group(1))["props"]


def mcp(tool, arguments):
    body = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": arguments}}
    request = urllib.request.Request(f"{base}/spinto/mcp", json.dumps(body).encode(), {
        "Authorization": f"Bearer {os.environ['SPINTO_MCP_TOKEN']}", "Content-Type": "application/json",
        "Accept": "application/json, text/event-stream", "MCP-Protocol-Version": "2025-11-25"})
    with urllib.request.urlopen(request, timeout=30) as answer:
        return json.loads(answer.read())["result"]["structuredContent"]["result"]


def value(known):
    return known.get("value") if isinstance(known, dict) and "state" in known else known


def run(detail):
    entries = [[entry["kindRaw"], entry["name"], entry["statusRaw"], str(value(entry["tries"]))] for entry in detail["entries"]]
    return {"status": detail["run"]["statusRaw"], "entries": sorted(entries)}


def batch(detail):
    summary = detail["batch"]
    return {key: summary[key] for key in ("totalJobs", "pendingJobs", "failedJobs", "processedJobs")} | {"members": len(detail["members"])}


[[status]] = rows(f"select status from workflow_runs where id = '{run_id}'")
steps = rows(f"select kind, name, status, tries from workflow_steps where run_id = '{run_id}'")
[[total, unfinished, failed]] = rows(f"select total_jobs, pending_jobs, failed_jobs from job_batches where id = '{batch_id}'")
[[members]] = rows(f"select count(*) from job_batch_jobs where batch_id = '{batch_id}'")
total, unfinished, failed = int(total), int(unfinished), int(failed)

page_batch = page(f"/spinto/batches/{batch_id}")["detail"]
seen = {
    "run": {
        "rows": {"status": status, "entries": sorted([kind, name, state, str(tries)] for kind, name, state, tries in steps)},
        "page": run(page(f"/spinto/runs/{run_id}")["detail"]),
        "mcp": run(mcp("inspect_workflow_run", {"run_id": run_id, "include": ["entries"]})),
    },
    "batch": {
        "rows": {"totalJobs": total, "pendingJobs": unfinished - failed, "failedJobs": failed, "processedJobs": total - unfinished, "members": int(members)},
        "page": batch(page_batch.get("value", page_batch)),
        "mcp": batch(mcp("inspect_batch", {"batch_id": batch_id})),
    },
}
agree = all(surfaces["rows"] == surfaces["page"] == surfaces["mcp"] for surfaces in seen.values())
print(json.dumps(seen, indent=1))
print("MATCH" if agree else "MISMATCH")
sys.exit(not agree)
