<div align="center">

<img src="desktop/src-tauri/icons/128x128.png" width="96" alt="Aidle icon">

# Aidle

**Run several coding agents in parallel, each isolated in its own git worktree.**

[![CI](https://github.com/JonatasAlves9/aidle/actions/workflows/ci.yml/badge.svg)](https://github.com/JonatasAlves9/aidle/actions/workflows/ci.yml)
[![License: AGPL-3.0-or-later](https://img.shields.io/badge/license-AGPL--3.0--or--later-blue.svg)](LICENSE)

</div>

![A workspace with the agent conversation on the left and the diff on the right](docs/images/workspace.png)

Aidle is a local orchestrator for [Claude Code](https://claude.com/claude-code). A headless Rust daemon manages worktrees, agent processes and terminals; a React UI (in the browser or in a Tauri desktop app) is where you follow the agents, approve what they want to run, review their diffs and open pull requests.

> **Status:** early, usable on macOS. CI also builds and tests on Linux and Windows with a fake agent, but real sessions have only been verified on macOS. See the [roadmap](docs/roadmap.md) and the [changelog](CHANGELOG.md).

## Features

- **Isolated workspaces:** one git worktree and branch per task, with per-repository setup and run scripts and an allocated port.
- **Live sessions:** streaming replies, tool calls, several sessions per workspace, model, effort and permission mode switching, token and cost tracking.
- **You stay in control:** permission requests, plans and agent questions show up as cards, and an overview lists everything waiting for you. Guardrails approve plain reads and refuse clearly destructive commands on their own.
- **Review in place:** diff against the base branch, line comments sent back to the agent, file browser and real terminals.
- **GitHub flow:** create, follow and merge pull requests through the `gh` CLI.
- **Routines:** prompts that run on a schedule.
- **Search and memory:** search every conversation (⌘K), and optionally start new ones with notes from earlier work in the same repository.
- **Conductor:** one built-in conversation that hands your requests to agents in other workspaces and reports when they finish or need you. The same tools are available to any agent through the daemon's [MCP server](docs/api.md#mcp-server).
- **Mascot and characters:** a pixel-art character, imported or drawn by the conductor ([format](docs/characters.md)), that the desktop app can keep floating on screen with alerts and a mini chat. Verified on macOS only, and not over full-screen apps or with several monitors.

| Overview | Permission request |
|---|---|
| ![Overview listing what needs your attention](docs/images/overview.png) | ![Card asking to allow a shell command](docs/images/permission.png) |

<sub>Screenshots use a demo repository and a scripted agent.</sub>

## How it works

```
 Tauri desktop app / browser
           │  REST + WebSocket (127.0.0.1, token)
           ▼
     Aidle daemon (Rust) ── SQLite
           │  stdio (stream-json) / PTY
           ▼
   claude · shells · git · gh
```

Some choices worth a look:

- **The daemon is the product.** The UI is just a client, so closing the window does not kill agents or terminals ([ADR 0001](docs/adr/0001-daemon-and-web-ui.md)).
- **Driving the CLI directly.** Claude Code is controlled over `stream-json`, including the permission protocol, validated in a [spike](docs/spikes/m1-claude-stream.md) before building on it.
- **A local API that runs commands needs care.** Loopback only, bearer token, `Host` and `Origin` checks against DNS rebinding and CSRF ([API](docs/api.md#access)).
- **Tests without spending tokens.** Fake `claude` and `gh` binaries cover sessions, permissions and pull requests end to end.
- **Typed contract.** TypeScript types are generated from the Rust DTOs, and CI fails if they drift.

## Download

Get the macOS app (Apple Silicon) from the [releases page](https://github.com/JonatasAlves9/aidle/releases). It is not notarized, so after moving it to `/Applications` run:

```sh
xattr -dr com.apple.quarantine /Applications/Aidle.app
```

## Running from source

You need [Rust](https://rustup.rs), Node 22+, [pnpm](https://pnpm.io), `git`, and an authenticated `claude` on your PATH. `gh` is optional, for pull requests.

```sh
git clone https://github.com/JonatasAlves9/aidle.git
cd aidle

# terminal 1: the daemon
cargo run -p aidle-daemon

# terminal 2: the web UI, at http://localhost:5173
cd ui && pnpm install && pnpm dev
```

To build the macOS app yourself, see [`desktop/`](desktop/README.md).

## Repository layout

| Path | Contents |
|---|---|
| `crates/aidle-daemon` | Headless daemon: orchestration and local API |
| `crates/aidle-agent` | Claude Code adapter and the fake agent used in tests |
| `crates/aidle-git` | Worktrees, file copying and scripts |
| `crates/aidle-host` | Pull requests via `gh`, behind a `GitHost` interface |
| `crates/aidle-store` | SQLite storage and migrations |
| `ui/` | Web UI (Vite, React, TypeScript) |
| `desktop/` | Tauri shell |
| `spikes/` | Throwaway experiments |
| `docs/` | Architecture, domain model, roadmap and decision records |

Code comments, test names and daemon logs are in Portuguese; the interface and documentation are in English.

## Documentation

- [Architecture](docs/architecture.md): components, processes and protocols
- [Domain model](docs/domain-model.md): entities and SQLite schema
- [Local API](docs/api.md)
- [Characters](docs/characters.md): the mascot's format
- [UI](docs/ui.md): what it does and design decisions
- [Roadmap](docs/roadmap.md)
- [Architecture decision records](docs/adr)

## License

[AGPL-3.0-or-later](LICENSE) © Jônatas Alves. If you distribute a modified version, or let others use it over a network, you must make its source available under the same license.

Aidle is an independent project, not affiliated with Anthropic. Claude Code is a separate product with its own terms.

## Author

Built by [Jônatas Alves](https://github.com/JonatasAlves9) · [portfolio](https://jonatasalvesdev.netlify.app/)
