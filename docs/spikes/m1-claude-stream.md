# M1 spike: driving Claude Code through `stream-json`

Code: [`spikes/claude-stream`](../../spikes/claude-stream) (Rust, tokio). Run with `cargo run` (needs an authenticated `claude` on PATH). Tested with Claude Code 2.1.337 on macOS.

## Result

| Roadmap item | Result |
|---|---|
| Event streaming | OK. One JSON per line on stdout, can be normalized into `AgentEvent` |
| Multiple turns in one process | OK. Keep stdin open and send one message per line |
| Cancellation | OK. `kill` ends it in milliseconds (tested mid-turn) |
| Session resume | OK. A new process with `--resume <session_id>` remembers the context and keeps the same `session_id` |
| Token usage and cost | OK. The `result` event carries `total_cost_usd` and `usage` |
| Permission requests (allow and deny) | OK. Via `--permission-prompt-tool stdio` (see below) |
| Partial text streaming | OK. With `--include-partial-messages`, `stream_event` with `text_delta` arrives |

## Observed protocol

Command:

```
claude -p --input-format stream-json --output-format stream-json --verbose \
       --permission-mode dontAsk [--resume <session_id>]
```

- **Input (stdin):** one line per message: `{"type":"user","message":{"role":"user","content":"..."}}`. Closing stdin ends the session after the turn.
- **Output (stdout):** events, one per line:
  - `system/init`: carries `session_id`, `model`, `tools`, `mcp_servers`. Only appears after the first user message.
  - `system/hook_started` and `hook_response`: the user's SessionStart hooks (noise for the daemon).
  - `system/session_state_changed`: `running` and other states.
  - `assistant`: `text` and `tool_use` blocks, with `usage`.
  - `user`: `tool_result` blocks.
  - `rate_limit_event`.
  - `result` (`success` or error): end of turn, with cost and `usage`.
- `--verbose` is required with `stream-json` output.
- `init` takes about 0.7 s after the first message (with the user's hooks and MCPs loading).

## Permissions (`--permission-prompt-tool stdio`)

Flags: `--permission-prompt-tool stdio --permission-mode manual`. The `--permission-prompt-tool` flag is not listed in `--help`, but it works and is what the SDKs use.

1. Before running a tool, the agent emits on stdout:
   ```json
   {"type":"control_request","request_id":"<uuid>",
    "request":{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash",
               "input":{"command":"touch hello.txt","description":"..."},
               "description":"...","permission_suggestions":[ ... ]}}
   ```
2. The agent **blocks** until it receives, on stdin:
   ```json
   {"type":"control_response","response":{"subtype":"success","request_id":"<uuid>",
    "response":{"behavior":"allow","updatedInput":{ ...input... }}}}
   ```
   or `{"behavior":"deny","message":"..."}`.
3. Allow: the tool runs and the `tool_result` comes back normally. Deny: the `tool_result` has `is_error: true` and the `message`, and the agent tells the user it could not run it and does not insist. Both cases tested (the file was or was not created, according to the decision).
4. `permission_suggestions` brings ready-made options for the UI ("always allow this command", "allow this directory", "change mode"), which the daemon can send back to save the rule.

Observed latency between `init` and the first request: 2 to 6 s (includes the model deciding on the call).

## Partial streaming

With `--include-partial-messages`, `stream_event` events arrive; the interesting ones have `event.delta.type == "text_delta"` with `event.delta.text`. In a short test (counting from 1 to 15) there were 6 deltas, the first after about 1.4 s, plus the full `assistant` message at the end. The UI should build the text from the deltas and replace it with the final message.

## Cost

`result.total_cost_usd` **accumulates per process**, not per turn:
- in the same process, turn 2 reported more than turn 1 in both runs;
- in a new process with `--resume`, the value started low again (0.0030 versus 0.0056 in the previous process).

Rule for the daemon: keep the last value per process and store the difference as the turn cost; when a new process starts (including with `--resume`), reset the baseline. This comes from two runs, and cost per turn varies with caching, so it is worth revalidating when the dashboard is built.

## Design implications

1. **One process per session, alive between turns.** The daemon stores `session_id` in `sessions.agent_session_id` and uses `--resume` after a restart or crash. Resuming worked without resending context.
2. **The turn ends at `result`**, not when the process ends. The session state machine (`running`/`idle`) should follow it.
3. **Noise from user configuration** (hooks, MCPs, skills) shows up in `init` and in hooks. `--bare` or `--setting-sources` can isolate the environment, but change the behavior the user expects.
4. **Cost:** accumulated per process; store the difference (see Cost).
5. **Permissions block the agent.** If the daemon dies or the UI never answers, the agent waits forever. The daemon must persist pending requests (`waiting_for_user`) and show them again after reconnecting.
6. **`kill_on_drop`** makes children die with the daemon, which also means restarting the daemon kills running agents. Surviving restarts ([ADR 0001](../adr/0001-daemon-and-web-ui.md)) requires detaching the process (separate process group or own supervisor).

## M2 checks (Claude Code 2.1.337, macOS)

Done while implementing `crates/aidle-agent`, with a Python driver and the `real_claude` test (`cargo test -p aidle-agent -- --ignored`).

- **A pending permission does not survive a restart.** I killed the process with a request open and resumed with `--resume`: the command did not run, and the agent only asked again (with a new `request_id`) after receiving a message. Rule for the daemon: on resume, mark old requests as expired (`permission_resolved` with `decision: expired`) and do not try to answer them.
- **"Always allow" works.** Sending back `updatedPermissions` with the suggested `addRules` rule stops the same command from asking again in the same process; a different command asks. The suggested destination is `localSettings`, which **would write `.claude/settings.local.json` inside the worktree**; the adapter changes it to `session` (valid only while the process lives). Not tested: whether a session rule survives `--resume` (assumed not).
- **`requires_action` state:** `session_state_changed` emits `requires_action` while a permission request is pending, and `running` once answered. Good for `waiting_for_user`.
- **Event order for a tool:** `assistant` with the `tool_use` → `requires_action` → `control_request` → `running` → `user` with the `tool_result`. `tool_result.content` is text (or a list of `text` blocks).
- **`result.usage` is per turn** (input, output, cache read and cache creation tokens); only `total_cost_usd` accumulates per process.
- **Failure paths:** `--resume` with a nonexistent id makes the process exit with an error on stderr; the adapter returns the code and the tail of stderr in the `Exited` event.

## Open items

- [ ] Compare with the Agent SDK. The language is decided (Rust); the question is whether the SDK exposes something the CLI does not. So far the CLI has covered every requirement.
- [ ] Run the spike and the `real_claude` test on Linux and Windows.
- [ ] Check whether a session "always allow" rule survives `--resume`.
- [ ] Optionally isolate the user's hooks, MCPs and skills per session (`--bare` / `--setting-sources`).
