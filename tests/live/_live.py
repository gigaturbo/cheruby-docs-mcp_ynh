"""What the checks on the installed app share. Run on the server with
passwordless sudo. Secrets are read from the root-only env file into memory,
never onto a command line: sudo logs its arguments.

The offline test has its own copy of call and tool, so adding a case there
makes no live check due.
"""

import json
import subprocess
import urllib.error
import urllib.request

APP = "cheruby-docs-mcp"
ENV = f"/var/www/{APP}/docs.env"


def sudo(*args):
    return subprocess.run(["sudo", "-n", *args], capture_output=True, text=True)


def env(key):
    return sudo("sed", "-n", f"s/^{key}=//p", ENV).stdout.strip()


def call(method, params=None, token="", port=0):
    """One MCP request on loopback: (200, the tool names) for a listing,
    ("ok" or "error", the text) for a tool call, (status, "") otherwise."""
    headers = {"Accept": "application/json, text/event-stream", "Content-Type": "application/json"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params or {}}).encode()
    req = urllib.request.Request(f"http://127.0.0.1:{port}/mcp", body, headers)
    try:
        with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(req, timeout=60) as resp:
            result = json.load(resp)["result"]
    except urllib.error.HTTPError as err:
        return err.code, ""
    if "tools" in result:
        return 200, " ".join(t["name"] for t in result["tools"])
    content = result["content"][0]
    return ("error" if result.get("isError") else "ok"), content.get("text") or content.get("mimeType", "")


def tool(name, token="", port=0, **arguments):
    return call("tools/call", {"name": name, "arguments": arguments}, token=token, port=port)
