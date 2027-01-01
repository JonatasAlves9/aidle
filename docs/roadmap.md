# Roadmap

Fixed initial scope: Claude Code as the only agent, daemon + web UI, Tauri as the shell, macOS/Linux/Windows.

## M0: Foundation
- Monorepo (daemon, `ui/`, `desktop/`), CI on the three OSes, lint and tests.
- CONTRIBUTING, license and SPDX headers ([ADR 0004](adr/0004-license-agpl.md)).
- Pick a name and a domain.
- **Done when:** CI is green on macOS, Linux and Windows with a "hello world" daemon.
- **State:** done, except the domain.

## M1: Agent spike (reduces the biggest risk)
- Run Claude Code over `stream-json` and compare it with the Agent SDK.
- Validate: streaming, session resume, cancellation, permission requests, token usage.
- Choose Rust or Node for the daemon ([ADR 0003](adr/0003-daemon-language.md)).
- **Done when:** a script talks to Claude Code in a worktree and resumes the session after the process is killed.

## M2: Local core (technical MVP)
- SQLite store and migrations. *(done: `crates/aidle-store`, [ADR 0007](adr/0007-sqlite-rusqlite.md))*
- Register a repository, create and archive workspaces (worktree, copy files, setup script). *(done: `crates/aidle-git` and the daemon's workspace service)*
- Create a session and talk to Claude Code, streaming to the UI. *(done: `crates/aidle-agent` and the daemon's session service)*
- REST + WS API, local token. *(done: [api.md](api.md))*
- Minimal UI: sidebar, chat, create workspace. *(done: [ui.md](ui.md); includes the permission card, originally planned for M3)*
- **Done when:** you can open two workspaces, run two agents in parallel and watch progress live.
- **State:** done and verified on macOS with the real `claude`, through the UI. CI passes on Linux and Windows, but with the fake agent and without terminal tests on Windows.

## M3: Complete workflow
- Terminal per workspace (PTY, xterm.js) and a `run` script with an allocated port. *(done; Windows still to be validated)*
- Diff against the target branch and inline comments sent to the agent. *(done, along with the file tree and the artifacts in `.context/`)*
- Status and sections in the sidebar, notifications when the agent finishes or needs input. *(done; notifications only fire while the UI is open)*
- Agents surviving a daemon restart (detached process or supervisor). *(done: one supervisor per agent, [ADR 0008](adr/0008-agent-supervisor.md); on Windows and Linux only validated by CI)*
- A versioned `aidle.json` in the repository overriding the database configuration. *(done: scripts and `copy`, only after approval; `baseBranch` and `shell` were left out)*
- **Done when:** you can go from "create workspace" to "change reviewed" without leaving the app.
- **State:** items done and tested on macOS. Real use still has to confirm the criterion above.

## M4: GitHub and packaging
- Create PRs, see CI and link the PR to the workspace (via `gh`, behind the `GitHost` interface; see [ADR 0006](adr/0006-github-via-gh.md)). *(done, with merge from the UI, background merge detection and archiving from the merged PR)*
- Accounts screen: `gh` login state and login from the interface (first, a spike to check that the `gh auth login --web` code can be read).
- Tauri shell: tray, native notifications, auto-update, installers (.dmg, .msi, .AppImage/.deb). *(the app already exists for local use on macOS, with notifications and a menu bar icon, see [desktop/](../desktop/README.md); the rest is missing)*
- Daemon as a user service.
- **Done when:** a public v0.1 release installable on all three OSes.

## M5: Orchestration
- MCP server in the daemon (create workspace and session, wait, read messages). *(done: `POST /mcp`, see [api.md](api.md#mcp-server))*
- A "conductor" agent delegating tasks to other workspaces. *(done: one built-in conversation with its own screen, task cards, and wake-ups when a task finishes, needs you or fails; see [ADR 0009](adr/0009-built-in-conductor.md). Delegation and its limits have a test against the real `claude` that is run by hand; the wake-ups were only tested with the fake agent)*
- Mascot characters in a text-grid format, with a settings page and two built-ins. *(done: [characters.md](characters.md))*
- AI authoring of characters through MCP tools with an image preview. *(done; the test against the real `claude` is run by hand)*
- Floating mascot window with bubble, mini chat, menu bar icon and global shortcut. *(done on macOS in code, opt-in; full-screen apps, all Spaces, several monitors, the shortcut being pressed, Windows and Linux/Wayland are not validated, see [ADR 0010](adr/0010-character-format-and-mascot-window.md))*
- Conversation search *(done, ⌘K)*, shortcuts and a command palette.

## M6: Remote access and hardening
- Remote access with TLS and per-device tokens. *(daemon done: second server, pairing code and per-device tokens, LAN and `tailscale serve`, see [api.md](api.md#remote-access-phones); desktop screen with the QR in Settings → Phone access; Android app in [mobile/](../mobile/README.md), debug APK only, not yet tested on a real device; iOS and release signing missing)*
- Optional sandbox (macOS, Linux, container).
- Cost and token dashboard.

## Later
- More agents (Codex, Gemini CLI, OpenCode) through `AgentAdapter`.
- Multi-repo projects, inline HTML artifacts, Linear/Jira/Notion integrations.
- Plugins.

## Risks to watch
| Risk | Mitigation |
|---|---|
| Changes in the Claude Code CLI | Thin adapter, contract tests, pin tested versions |
| Windows (PTY, long paths, sandbox) | CI on Windows (on pushes to `main`), container sandbox first |
| State across worktrees (ports, node_modules, DB) | Port per workspace, setup scripts, best-practice docs |
| Slow UI with many streaming sessions | Virtualization, event throttling, render only the visible session |
