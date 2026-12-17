# ADR 0003: Daemon language

Status: accepted

## Context
The daemon manages processes, PTYs, git and SQLite, and is distributed with the app.

## Options
- **Rust:** a single binary, `portable-pty` covers ConPTY, same toolchain as Tauri. Steeper learning curve and slower iteration.
- **Node/TS:** faster start, and Anthropic's Agent SDK is TS/Python. Distribution requires bundling the runtime. Native PTY (`node-pty`) complicates the build.

## Decision
Rust. The M1 spike now only validates *how* to talk to Claude Code (CLI stream-json, or a minimal sidecar if the Agent SDK is needed), no longer the daemon language.
