#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Fills a demo daemon with a repository, workspaces and sessions (see README.md here)."""
import json
import sys
import time
import urllib.request

port, token, repo_path = sys.argv[1], open(sys.argv[2]).read().strip(), sys.argv[3]
base = f"http://127.0.0.1:{port}"


def call(method, path, body=None):
    req = urllib.request.Request(
        base + path, method=method, data=None if body is None else json.dumps(body).encode(),
        headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json"})
    with urllib.request.urlopen(req) as r:
        raw = r.read()
    return json.loads(raw) if raw else None


def wait(fn, what, timeout=60):
    end = time.time() + timeout
    while time.time() < end:
        if (v := fn()):
            return v
        time.sleep(0.5)
    sys.exit(f"timed out waiting for {what}")


def workspace(repo, name, status):
    ws = call("POST", "/workspaces", {"repositoryId": repo["id"], "name": name})
    wait(lambda: call("GET", f"/workspaces/{ws['id']}")["state"] == "ready", f"{name} to be ready")
    if status != "in_progress":
        call("PATCH", f"/workspaces/{ws['id']}", {"status": status})
    return ws


def session(ws, title, *messages):
    s = call("POST", f"/workspaces/{ws['id']}/sessions", {"title": title})
    for m in messages:
        call("POST", f"/sessions/{s['id']}/messages", {"text": m})
        # a turn is over when it is idle, or stopped on a card waiting for you
        time.sleep(1)
        wait(lambda: (d := call("GET", f"/sessions/{s['id']}"))["state"] != "working"
             or d.get("pendingPermissions"), f"{title} to answer", 90)
    return s


repo = call("POST", "/repositories", {"path": repo_path})
dark = workspace(repo, "dark-mode", "in_progress")
tests = workspace(repo, "cart-tests", "in_progress")
price = workspace(repo, "rounding", "in_progress")
done = workspace(repo, "faster-search", "review")

session(dark, "Dark mode", "Add a dark mode to the storefront, with a toggle that remembers the choice.")
session(tests, "Cart tests", "Write tests for the cart total and run them.")
session(price, "Rounding", "Ask me how prices should be rounded at checkout.")
print("demo ready")
