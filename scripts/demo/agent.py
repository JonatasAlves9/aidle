#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Scripted stand-in for `claude`, used only to take README screenshots (see README.md here).

Speaks enough of the stream-json protocol for the daemon: replies with canned text, edits files
in its working directory and, for some prompts, asks for permission or asks a question.
"""
import json
import sys
import time
from pathlib import Path

if len(sys.argv) > 1 and sys.argv[1] == "mcp":
    sys.exit(0)

sid = f"demo-{time.time_ns()}"


def emit(v):
    print(json.dumps(v), flush=True)


def state(s):
    emit({"type": "system", "subtype": "session_state_changed", "state": s, "session_id": sid})


def say(text):
    # a few deltas first, so the reply streams in like the real thing
    for w in text.split(" "):
        emit({"type": "stream_event", "session_id": sid, "event": {
            "type": "content_block_delta", "delta": {"type": "text_delta", "text": w + " "}}})
        time.sleep(0.02)
    emit({"type": "assistant", "session_id": sid, "message": {
        "id": f"msg_{time.time_ns()}", "role": "assistant", "content": [{"type": "text", "text": text}]}})


def tool(name, tool_input, result):
    tid = f"toolu_{time.time_ns()}"
    emit({"type": "assistant", "session_id": sid, "message": {
        "id": f"msg_{tid}", "role": "assistant",
        "content": [{"type": "tool_use", "id": tid, "name": name, "input": tool_input}]}})
    emit({"type": "user", "session_id": sid, "message": {"role": "user", "content": [
        {"tool_use_id": tid, "type": "tool_result", "content": result, "is_error": False}]}})


def write(path, content):
    p = Path(path)
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(content)


def control_reply(req):
    sub = req["request"]["subtype"]
    out = {}
    if sub == "initialize":
        out = {"commands": [{"name": "compact", "description": "Summarize the conversation", "argumentHint": ""},
                            {"name": "review", "description": "Review a pull request", "argumentHint": ""}],
               "agents": [{"name": "Explore", "description": "Search the code"}]}
    elif sub == "get_usage":
        out = {"subscription_type": "max", "rate_limits": {
            "five_hour": {"utilization": 31}, "seven_day": {"utilization": 12}}}
    elif sub == "get_context_usage":
        out = {"totalTokens": 18400, "maxTokens": 200000}
    elif sub == "mcp_status":
        out = {"mcpServers": []}
    else:
        return
    emit({"type": "control_response", "response": {
        "subtype": "success", "request_id": req["request_id"], "response": out}})


def wait_reply():
    for line in sys.stdin:
        r = json.loads(line)
        if r.get("type") == "control_response":
            return r["response"]["response"]
    sys.exit(0)


THEME_CSS = """:root {
  --bg: #ffffff;
  --fg: #1a1a1a;
  --muted: #6b6b6b;
  --accent: #e4572e;
}

:root[data-theme='dark'] {
  --bg: #121212;
  --fg: #f2f2f2;
  --muted: #9a9a9a;
}
"""

THEME_JS = """const KEY = 'theme'

export function currentTheme() {
  return localStorage.getItem(KEY) ?? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')
}

export function applyTheme(theme) {
  document.documentElement.dataset.theme = theme
  localStorage.setItem(KEY, theme)
}

export function toggleTheme() {
  applyTheme(currentTheme() === 'dark' ? 'light' : 'dark')
}
"""

CART_TEST = """import { test } from 'node:test'
import assert from 'node:assert/strict'
import { total } from './cart.js'

test('adds up the items', () => {
  assert.equal(total([{ price: 10, qty: 2 }, { price: 5, qty: 1 }]), 25)
})

test('an empty cart costs nothing', () => {
  assert.equal(total([]), 0)
})
"""


def turn(text):
    low = text.lower()
    state("running")
    if "dark" in low:
        say("I'll start with how the colors are defined today, then add a dark palette and a toggle.")
        tool("Read", {"file_path": "src/styles.css"}, "…")
        write("src/theme.css", THEME_CSS)
        tool("Write", {"file_path": "src/theme.css"}, "File created")
        write("src/theme.js", THEME_JS)
        tool("Write", {"file_path": "src/theme.js"}, "File created")
        say("Done. The palette lives in `src/theme.css` as CSS variables, and `src/theme.js` picks "
            "the saved choice (or the system preference) and exposes `toggleTheme()`.\n\n"
            "- Dark values override the variables under `[data-theme='dark']`\n"
            "- The choice is kept in `localStorage`\n\n"
            "Want the toggle in the header, or in the settings page?")
    elif "test" in low:
        say("I'll add tests for the cart total, then run the suite.")
        write("src/cart.test.js", CART_TEST)
        tool("Write", {"file_path": "src/cart.test.js"}, "File created")
        cmd = "node --test"
        tid = f"toolu_{time.time_ns()}"
        inp = {"command": cmd, "description": "Run the test suite"}
        emit({"type": "assistant", "session_id": sid, "message": {"id": "msg_t", "role": "assistant", "content": [
            {"type": "tool_use", "id": tid, "name": "Bash", "input": inp}]}})
        state("requires_action")
        emit({"type": "control_request", "request_id": f"req-{tid}", "request": {
            "subtype": "can_use_tool", "tool_name": "Bash", "display_name": "Bash", "input": inp,
            "description": "Run the test suite", "tool_use_id": tid,
            "permission_suggestions": [
                {"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": cmd}],
                 "behavior": "allow", "destination": "localSettings"}]}})
        reply = wait_reply()
        state("running")
        ok = reply.get("behavior") == "allow"
        emit({"type": "user", "session_id": sid, "message": {"role": "user", "content": [
            {"tool_use_id": tid, "type": "tool_result", "is_error": not ok,
             "content": "2 tests passed" if ok else "denied"}]}})
        say("Both tests pass." if ok else "Understood, I won't run it.")
    elif "ask" in low or "currency" in low:
        say("Before I change the checkout, one decision is yours.")
        qid = f"toolu_{time.time_ns()}"
        emit({"type": "control_request", "request_id": f"req-{qid}", "request": {
            "subtype": "can_use_tool", "tool_name": "AskUserQuestion", "tool_use_id": qid,
            "input": {"questions": [{
                "question": "How should prices be rounded?", "header": "Rounding", "multiSelect": False,
                "options": [{"label": "Round half up", "description": "2.345 becomes 2.35"},
                            {"label": "Banker's rounding", "description": "2.345 becomes 2.34"}]}]}}})
        state("requires_action")
        wait_reply()
        state("running")
        say("Got it, applying that in the checkout.")
    else:
        say("Looking into it.")
    emit({"type": "rate_limit_event", "rate_limit_info": {"unifiedWindows": {
        "five_hour": {"utilization": 0.31}, "seven_day": {"utilization": 0.12}}}})
    emit({"type": "result", "subtype": "success", "is_error": False, "session_id": sid,
          "modelUsage": {"claude-sonnet-5-5": {"contextWindow": 200000}}, "total_cost_usd": 0.18,
          "usage": {"input_tokens": 900, "output_tokens": 420,
                    "cache_read_input_tokens": 16000, "cache_creation_input_tokens": 1100}})
    state("idle")


started = False
for line in sys.stdin:
    try:
        v = json.loads(line)
    except ValueError:
        continue
    if v.get("type") == "control_request":
        control_reply(v)
    if v.get("type") != "user":
        continue
    if not started:
        started = True
        emit({"type": "system", "subtype": "init", "session_id": sid, "model": "claude-sonnet-5-5",
              "tools": [], "mcp_servers": []})
    content = v["message"]["content"]
    if isinstance(content, list):
        content = " ".join(b.get("text", "") for b in content if isinstance(b, dict))
    turn(content)
