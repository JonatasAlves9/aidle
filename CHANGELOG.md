# Changelog

Notable changes to Aidle. Versions follow [Semantic Versioning](https://semver.org); before 1.0, anything may change.

## [Unreleased]

### Added
- Sidebar sections to group workspaces, with drag and drop and collapsible groups
- `aidle.json` in the repository overrides scripts and copied files, after you approve it

### Changed
- A turn in progress now survives a daemon restart

## [0.0.1] - 2026-12-08

First packaged build (macOS, Apple Silicon).

### Added
- Headless daemon with a token-protected local REST and WebSocket API
- Workspaces as git worktrees, with setup and run scripts
- Claude Code sessions with streaming, permission requests, plans and questions
- Diff review with line comments, file browser and terminals
- Pull requests through `gh`, with background merge detection
- Routines that run a prompt on a schedule
- Web UI and Tauri desktop app

[0.0.1]: https://github.com/JonatasAlves9/aidle/releases/tag/v0.0.1
