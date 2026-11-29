#!/usr/bin/env python3
"""The agent session of the video "ai-symbol": the tool calls by which Claude made the
symbol of the BODAS controller RC27-18/40, sent to the MCP server once more.

Starts `openecraft-cli mcp` (JSON-RPC on stdin / stdout) in the folder `session/`
beside this script, the only folder its tools may use, and writes there:
`rc27_18_40.oec` (the project the video opens in the editor), `page.svg` (its page)
and `transcript.json` (every call with its arguments and its answer, which the video
shows). The symbol definitions come from `symbols.py`.

    python session.py [path of openecraft-cli]      # default: target/release, target/debug
"""

import json
import os
import subprocess
import sys

import symbols

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
OUT = os.path.join(HERE, "session")
EXE = "openecraft-cli.exe" if os.name == "nt" else "openecraft-cli"
PROJECT = "rc27_18_40.oec"
TAG = "-A1"

# Where the blocks are on the page (mm): the insertion point is the first connection
# point of the left side, or the place it would be at.
PLACES = {
    "supply": (24, 44), "inputs_1": (116, 44), "outputs_lp": (124, 136), "inputs_2": (208, 44),
    "outputs_1": (292, 44), "outputs_2": (292, 140), "outputs_3": (352, 44),
}


def server():
    if len(sys.argv) > 1:
        return sys.argv[1]
    for profile in ("release", "debug"):
        path = os.path.join(ROOT, "target", profile, EXE)
        if os.path.isfile(path):
            return path
    sys.exit("openecraft-cli not found: cargo build -p openecraft-cli, or give its path")


class Client:
    def __init__(self, exe):
        env = dict(os.environ, OPENECRAFT_MCP_ROOT=OUT)
        env.pop("OPENECRAFT_MCP_TOOLS", None)
        self.proc = subprocess.Popen([exe, "mcp"], cwd=OUT, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
        self.next_id = 0
        self.calls = []

    def request(self, method, params):
        self.next_id += 1
        self.proc.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params}) + "\n")
        self.proc.stdin.flush()
        line = self.proc.stdout.readline()
        if not line:
            sys.exit("the MCP server stopped")
        reply = json.loads(line)
        if "error" in reply:
            sys.exit(f"{method}: {reply['error']}")
        return reply["result"]

    def notify(self, method):
        self.proc.stdin.write(json.dumps({"jsonrpc": "2.0", "method": method}) + "\n")
        self.proc.stdin.flush()

    def tool(self, step, tool_name, **arguments):
        """Calls a tool and keeps the call with its answer for the transcript."""
        name = tool_name
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        text = result["content"][0]["text"]
        try:
            value = json.loads(text)
        except ValueError:
            value = text
        self.calls.append({"step": step, "tool": name, "arguments": arguments, "result": value, "error": bool(result.get("isError"))})
        if result.get("isError"):
            self.save()
            sys.exit(f"{name}: {text}")
        return value

    def save(self):
        with open(os.path.join(OUT, "transcript.json"), "w", encoding="utf-8", newline="\n") as f:
            json.dump(self.transcript, f, indent=1, ensure_ascii=False)

    def close(self):
        self.proc.stdin.close()
        self.proc.wait()


def main():
    os.makedirs(OUT, exist_ok=True)
    c = Client(server())
    init = c.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "openecraft-video-ai-symbol", "version": "1.0"}})
    c.notify("notifications/initialized")
    tools = c.request("tools/list", {})["tools"]
    c.transcript = {"server": init["serverInfo"], "tools": len(tools), "calls": c.calls}

    # A project to hold the symbol, and a look whether there is one for the part already.
    c.tool("project", "new_project", name="BODAS controller RC27-18/40", path=PROJECT, overwrite=True)
    c.tool("project", "list_symbols", query="RC27")

    # The tool that takes symbol definitions is not one of the core tools.
    c.tool("define", "find_tools", query="symbol definitions")
    c.tool("define", "describe_tool", name="merge_symbol_definitions")
    definitions = symbols.definitions()
    merged = c.tool("define", "call_tool", name="merge_symbol_definitions", arguments={"definitions": {"items": definitions}})
    listed = c.tool("define", "list_symbols", query="rc27")

    # One device, its seven function blocks on a page.
    c.tool("place", "set_page", page="1", description="BODAS controller RC27-18/40 (R917013301)")
    for block in symbols.BLOCKS:
        x, y = PLACES[block[0]]
        c.tool("place", "place_symbol", page="1", symbol=symbols.key(block[0]), x=x, y=y, tag=TAG)

    check = c.tool("check", "check")
    c.tool("check", "list_devices")
    c.tool("save", "export", format="svg", page="1", path="page.svg")
    c.tool("save", "save_project")
    c.save()
    c.close()
    print(f"{len(c.calls)} tool calls; merged: {json.dumps(merged)[:300]}")
    print("symbols:", json.dumps(listed)[:600])
    print("check:", json.dumps(check)[:1200])


if __name__ == "__main__":
    main()
