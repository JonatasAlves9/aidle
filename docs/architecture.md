# Architecture

This document describes the target design; the [roadmap](roadmap.md) says what is already built.

## Overview

```
┌──────────────────────────┐   ┌─────────────────────────┐
│ Tauri shell (desktop)    │   │ Browser (remote access) │
│  └─ WebView → web UI     │   │  └─ web UI              │
└────────────┬─────────────┘   └────────────┬────────────┘
             │  HTTP (REST) + WebSocket (events)
             ▼
┌────────────────────────────────────────────────────────┐
│ Daemon (headless process, one instance per user)       │
│  ├─ API server (REST + WS, local token auth)           │
│  ├─ Repo & Worktree manager   (git)                    │
│  ├─ Agent runner              (Claude Code adapter)    │
│  ├─ Terminal service          (PTY per workspace)      │
│  ├─ Script runner             (setup / run / archive)  │
│  ├─ Git/PR service            (git + gh)               │
│  ├─ Event bus                 (internal, fan-out to WS)│
│  ├─ Store                     (SQLite)                 │
│  ├─ MCP server                (POST /mcp)              │
│  └─ Conductor and characters                           │
└────────────────────────────────────────────────────────┘
             │ spawn / stdio / PTY
             ▼
   claude (CLI)  ·  shells  ·  git  ·  gh
```

## Principles

1. **The daemon is the product.** Desktop and web are clients. Closing the window does not kill agents.
2. **Local-first.** Data in SQLite on the user's disk. No mandatory telemetry. The user's own keys.
3. **Thin adapters.** The core knows nothing about Claude Code specifics, only the `AgentAdapter` interface.
4. **Events are the UI's source of truth.** The UI rebuilds state from a snapshot plus the event stream.
5. **Cross-platform from day one.** No hardcoded `sh`, no fixed path separators, no macOS-only sandbox without a fallback.

## Components

### Daemon

- **Rust** ([ADR 0003](adr/0003-daemon-language.md)): shares the Tauri ecosystem, ships as one binary, good at PTYs and processes.
- Listens on `127.0.0.1` by default, with a token generated on first run (file with 0600 permissions). Remote access is opt-in and requires TLS and authentication (see "Security").
- Can be installed as a user service (launchd, systemd --user, Task Scheduler) or started by Tauri on demand.

### Repo & Worktree manager

- `git worktree add -b <branch> <dir> <base>` to create, `git worktree remove` to archive.
- Default directory: `~/aidle/workspaces/<repo>/<name>`.
- Copies configured files (`.env` etc.) and runs the setup script.
- Serializes git operations per repository (mutex), because worktrees share `.git`.
- Uses the `git` CLI (more compatible than libgit2 for worktrees).

### Agent runner

- Interface:

```ts
interface AgentAdapter {
  id: string                                  // "claude-code"
  start(opts: StartOpts): AgentProcess         // cwd, model, permission mode, resume id
  send(proc, message): void
  cancel(proc): void
  // emits normalized events: message, tool_use, tool_result, permission_request, status, usage, error
}
```

- **Claude Code:** `claude -p --output-format stream-json --input-format stream-json` for a structured session, resumed by session id. Permissions are handled by the daemon and shown in the UI. See the [M1 spike](spikes/m1-claude-stream.md).
- Each session is a supervised child process. The daemon keeps the session id to resume after a restart.
- Events are normalized and written to `session_events` (append-only).

### Terminal service

- One PTY per terminal (`portable-pty`, which covers ConPTY on Windows).
- Output kept in a ring buffer and streamed over WebSocket to xterm.js.

### Script runner

- `setup`, `run` and `archive` scripts defined per repository.
- Injected variables: `WORKSPACE_NAME`, `WORKSPACE_PATH`, `ROOT_PATH`, `BASE_BRANCH` and `PORT` (allocated per workspace, to avoid conflicts).
- Shell chosen per platform (`sh`/`bash` on Unix, PowerShell on Windows).

### Git/PR service

- Workspace diff against the target branch (`git diff base...HEAD` plus uncommitted changes).
- The `gh` CLI for PRs and CI ([ADR 0006](adr/0006-github-via-gh.md)).
- Periodic check of open PRs, so a merge done on GitHub moves the workspace to `done` without the UI open (rules in [api.md](api.md#pull-requests)).
- Diff comments become messages to the agent.

### Event bus and API

- REST for commands and queries, WebSocket for events. Routes, messages and the reconnection protocol are in [api.md](api.md).
- TypeScript types generated from the Rust DTOs (`ts-rs`). An OpenAPI contract may come later, if there are outside clients.
- Reconnection: the client sends `lastEventId` and the daemon replays the missed session events.

### MCP server

`POST /mcp`, inside the API server: stateless JSON-RPC over HTTP, so an agent can list repositories and workspaces, start and follow tasks, stop and archive them, and draw characters. Tools and limits are in [api.md](api.md#mcp-server).

### Conductor

One built-in conversation (persona `Maestro`) that delegates to other workspaces and never does the work itself ([ADR 0009](adr/0009-built-in-conductor.md)). It is an ordinary Claude Code session in a hidden workspace of kind `conductor`, started with:

- the daemon's MCP server as its only one (`--mcp-config` with `--strict-mcp-config`), authenticated with a [token that opens only `/mcp`](api.md#the-conductors-token);
- the Aidle tools allowed without a card, and writing, executing and sub-agent tools denied (`--disallowedTools`);
- guardrails of its own: anything else the list does not name is refused, except reading and searching (`Read`, `Glob`, `Grep`, `WebSearch`, `WebFetch`, `ToolSearch`), which follow the usual permission flow, as do questions;
- a persona appended to the system prompt.

Its `send_message` to a session in automatic permission mode waits for you to approve the exact text on a card ([api.md](api.md#conductor-messages-to-automatic-sessions)). The session's actor owns that request, so stopping the turn and answering it cannot cross.

It does not block waiting for tasks. The daemon wakes it:

1. The conductor calls `start_task`; the new workspace records the conductor's session in `parent_session_id`. The conductor ends its turn.
2. A session in that workspace finishes a turn, asks for permission or an answer, or fails.
3. The daemon queues a notice, waits 3 seconds for others, and until the conductor is idle (at most 6 deliveries per minute).
4. If the conductor's context is over 80% full, it sends `/compact` first (marked `source: "auto_compact"`).
5. It sends one user message starting with `[task update]`, marked `source: "task_update"` ([api.md](api.md#task-updates)).
6. The conductor answers in a few lines. Permissions of the task are still approved by you, in its workspace.

The queue is in memory only.

### Characters

The daemon validates and stores the mascot's characters and renders the PNG previews; the UI only turns their grids into canvas pixels ([characters.md](characters.md), [ADR 0010](adr/0010-character-format-and-mascot-window.md)).

### Web UI

- React + TypeScript + Vite, with a store fed by events.
- xterm.js (terminal), diff view, markdown and tool call rendering.
- Layout: sidebar (workspaces by status), center panel (chat), side panel (diff, terminal, files).

### Tauri shell

- Starts (or connects to) the daemon, opens the WebView on the UI and handles native notifications, and, only while the floating mascot is on, the menu bar icon and the global shortcut; deep links and auto-update are planned.
- No business logic.
- Two windows: `main` and, on demand, `pet`, the [floating mascot](ui.md#floating-mascot). Each has its own capability (`desktop/src-tauri/capabilities/`), and every app command is a permission that a capability must list.

| Window | Capability | Can |
|---|---|---|
| `main` | `default.json` | core defaults, window theme, effects and dragging, the folder picker, opening links, and the commands to connect, notify, take a pending navigation, set the shortcut, show or hide the mascot and reset its position |
| `pet` | `pet.json` | events, dragging itself, and the commands to connect, open the main window, show or hide the mascot, report ready, resize and open its menu. No dialog, links or notifications |

The `pet` window runs the same UI and uses the same daemon token as the main one: the boundary limits what it can ask of the shell, not of the daemon.

## Per-repository configuration

The configuration lives in the database (`repositories` table, edited through the API and the Settings screen). A versioned `aidle.json` at the repository root overrides the fields it defines; the daemon reads it from the worktree, so the version of the branch in use applies.

**Approval:** the file defines commands and the branch may come from someone else, so the daemon only uses it after the user approves that exact content (`trusted_configs`, per repository). Without approval, or with an invalid file, workspace creation and the setup and run scripts stop; archiving still works, with the database script. Approval covers the text of `aidle.json`, not the scripts it calls.

```json
{
  "scripts": {
    "setup": "pnpm install",
    "run": "pnpm dev --port $PORT",
    "archive": ""
  },
  "copy": [".env", ".env.local"],
  "namedScripts": [{ "name": "Reinstall app", "command": "scripts/install-mac.sh" }],
  "guardrails": {
    "allow": ["Bash(cargo test:*)", "Edit"],
    "deny": ["Bash(git push:*)"],
    "ask": ["Bash(git commit:*)"]
  }
}
```

Personal settings and secrets stay in the user's store, not in the repository.

## Security

- Agents execute arbitrary code. Layers:
  1. The agent's permission mode (plan / ask / accept) per session.
  2. Guardrails (`crates/aidle-daemon/src/guardrails.rs`): every permission request goes through them before it becomes a card. See below.
  3. Working directory restricted to the worktree (best effort).
  4. Optional sandbox (planned): `sandbox-exec` (macOS), bubblewrap/landlock (Linux), container (all). Windows starts with container/WSL only.
- **Guardrails** decide a permission request with one of three verdicts: *deny* (the agent gets the refusal with the reason and keeps going), *allow* (no card) or *ask* (the usual card, and the default). Order: built-in denials, then `deny`, then `ask`, then `allow`; a denial is never overridden.
  - Built-in denials: `sudo`, recursive `rm` outside the worktree (or of the worktree itself), force push, `curl | sh`, writing to a device or formatting a disk, and `Write`/`Edit` outside the worktree or inside `.git`. It also looks inside `bash -c "..."`, `env` and `time`.
  - Built-in approvals are narrow on purpose: known read-only commands (`ls`, `cat`, `grep`, `git status`, `git log`, `git diff`, ...) with every path inside the worktree and no redirection, `$(...)`, backticks, subshell or comment. Anything else asks.
  - `aidle.json` can add rules (`Bash(cmd)`, `Bash(cmd:*)` for a prefix, or a bare tool name such as `Edit`), and like its scripts they only count after you approve the file. An invalid rule makes the file invalid. `AskUserQuestion` and `ExitPlanMode` always reach you.
  - Decisions made this way are recorded as `permission_resolved` events with `auto: true` and the rule; the UI shows only the refusals, as a note.
  - It is a text filter, not a sandbox: shell has too many ways to say the same thing and symlinks are not resolved. That is why approvals are narrow and denials cover only what is clearly destructive.
- **MCP server** (`POST /mcp`) lets an agent start other agents. It accepts the API token or the conductor's [own token](api.md#the-conductors-token), which opens no other route. It cannot use automatic permission mode and counts toward a limit of 8 agents working at once, so permission cards still reach you and a runaway agent cannot fan out forever.
- **Task updates** quote what other agents wrote into the conductor's conversation, which is a way for prompt injection to reach it. The quotes are flattened to one line and cut, the persona says they are reports and not instructions, and the conductor cannot write or execute. That lowers the risk without removing it ([ADR 0009](adr/0009-built-in-conductor.md)).
- **Memory** puts text from past conversations into a new agent's prompt. That text can carry whatever an agent once read from the web or a file, so it is framed as background to verify, limited to three short notes, shown in the chat, and off unless you turn it on for the repository.
- Local API: mandatory token, loopback bind, `Host` and `Origin` checks (against DNS rebinding and CSRF). Only the UI's own origin is accepted, because the API runs commands (agent and terminal).
- Remote access (planned): only with TLS, per-device tokens and the option to sit behind the user's own proxy or tunnel.
- Integration secrets go in the OS keychain.

## Persistence and recovery

- SQLite in WAL mode. Versioned migrations.
- On restart the daemon reconciles: existing worktrees, sessions marked "running" with no live process, lost terminals.

## Open questions

- Windows: sandbox and worktree behavior with long paths.
