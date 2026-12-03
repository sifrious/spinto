"""Calls every Spinto MCP tool over stdio and over HTTP, and checks that both give the same answer.

    SPINTO_MCP_TOKEN=... python3 -I mcp_sweep.py <app dir> <app binary> <base url> <out dir>

The arguments come from the answers themselves: the first run, its first entry, the first job and the
first batch. A tool that answers with an error, or that this script can't call, fails the sweep.
Each answer is kept in <out dir>/<tool>.json. The tools only read, and so does this script.
"""
import json, os, pathlib, re, subprocess, sys, urllib.request

directory, binary, base, out = sys.argv[1], sys.argv[2], sys.argv[3].rstrip("/"), pathlib.Path(sys.argv[4])
out.mkdir(parents=True, exist_ok=True)
CLIENT = {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "verify", "version": "0"}}


class Stdio:
    def __init__(self):
        env = dict(os.environ, LOG_CHANNEL="stderr", NO_COLOR="1")
        self.server = subprocess.Popen([binary, "spinto:mcp"], cwd=directory, env=env, text=True,
                                       stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.number = 0
        self.ask("initialize", CLIENT)
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def send(self, message):
        self.server.stdin.write(json.dumps(message) + "\n")
        self.server.stdin.flush()

    def ask(self, method, params):
        self.number += 1
        self.send({"jsonrpc": "2.0", "id": self.number, "method": method, "params": params})
        for line in self.server.stdout:
            reply = json.loads(line)
            if reply.get("id") == self.number:
                return reply
        sys.exit(f"spinto:mcp closed its output before answering {method}")


class Http:
    def ask(self, method, params):
        body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode()
        request = urllib.request.Request(f"{base}/spinto/mcp", body, {
            "Authorization": f"Bearer {os.environ['SPINTO_MCP_TOKEN']}", "Content-Type": "application/json",
            "Accept": "application/json, text/event-stream", "MCP-Protocol-Version": "2025-11-25"})
        with urllib.request.urlopen(request, timeout=30) as answer:
            return json.loads(answer.read())


def stable(value):
    """Leaves out what differs between two reads of the same records: when they read, and what they counted
    from that moment, such as a window's ends, an age or a time inside a sentence."""
    if isinstance(value, dict):
        moving = {"readAt", "readStartedAt", "readFinishedAt", "oldestPendingAgeMs", "probe", "since", "until"} | ({"durationMs"} if value.get("durationIsFinal") is False else set())
        return {key: stable(item) for key, item in value.items() if key not in moving}
    if isinstance(value, str) and " " in value:
        return re.sub(r"\d{4}-\d\d-\d\dT[\d:.]+Z", "<time>", value)
    return [stable(item) for item in value] if isinstance(value, list) else value


def plain(value):
    """A `Known` value's value; anything else as it is."""
    return value.get("value") if isinstance(value, dict) and "state" in value else value


def first(value, key):
    """The first `key` anywhere in an answer that has a value."""
    if isinstance(value, dict):
        if isinstance(plain(value.get(key)), (str, int)):
            return plain(value[key])
        value = list(value.values())
    for item in value if isinstance(value, list) else []:
        if (found := first(item, key)) is not None:
            return found
    return None


stdio, http = Stdio(), Http()
tools = stdio.ask("tools/list", {})["result"]["tools"]
known, failures = {"query": "customer"}, []


def call(tool, arguments):
    name = tool["name"]
    params = {"name": name, "arguments": arguments}
    answers = {}
    for transport, client in (("stdio", stdio), ("http", http)):
        reply = client.ask("tools/call", params)
        result = reply.get("result", {})
        if "error" in reply or result.get("isError"):
            failures.append(f"{name} over {transport}: {json.dumps(reply)[:300]}")
        answers[transport] = result.get("structuredContent")
    same = stable(answers["stdio"]) == stable(answers["http"])
    if not same:
        failures.append(f"{name}: stdio and HTTP answer differently")
    (out / f"{name}.json").write_text(json.dumps({"arguments": arguments, **answers}, indent=1) + "\n")
    print(f"{'same' if same else 'DIFFERENT':9} {name} {json.dumps(arguments)}")
    return (answers["stdio"] or {}).get("result")


# The tools that need nothing first: their answers name what the others need. `list_queues` is the very first,
# because the environment says what each process's queue drivers answered when it last asked them.
for tool in sorted(tools, key=lambda tool: (len(tool["inputSchema"].get("required") or []), tool["name"] != "list_queues")):
    required = tool["inputSchema"].get("required") or []
    missing = [name for name in required if name not in known]
    if missing:
        failures.append(f"{tool['name']} wasn't called: nothing read so far gives {', '.join(missing)}")
        continue
    answer = call(tool, {name: known[name] for name in required})
    if answer is None:
        continue
    if tool["name"] == "list_workflow_runs":
        runs = plain(answer["page"])["items"]
        known["run_id"] = next((run["id"] for run in runs if run["status"] == "completed"), runs[0]["id"] if runs else None)
    elif tool["name"] == "list_job_history":
        known["job"] = first(answer, "job")
    elif tool["name"] == "list_failed_jobs":
        known["batch_id"] = first(answer, "batchId")
    elif tool["name"] == "inspect_workflow_run":
        known["entry_id"] = first(answer["entries"], "id")
    known = {name: value for name, value in known.items() if value is not None}

stdio.server.stdin.close()
stdio.server.wait(10)
print(f"{len(tools)} tools, {len(failures)} problems")
for failure in failures:
    print(f"FAIL {failure}")
sys.exit(bool(failures))
