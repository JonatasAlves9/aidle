# desktop/

The desktop app: a thin [Tauri](https://tauri.app) shell around the web UI ([ADR 0002](../docs/adr/0002-tauri-shell.md)). No business logic. Verified on macOS only.

## Building the app

You need Rust 1.90 or newer, Node, pnpm and, on macOS, the Xcode tools.

```sh
cd desktop
pnpm install
pnpm build     # builds the UI and the daemon, then bundles them
```

The result is in `src-tauri/target/release/bundle/macos/Aidle.app`; copy it to `/Applications`. `pnpm dev` opens the app without bundling. It is signed locally (ad hoc) and not notarized, so a downloaded copy is blocked by macOS until its quarantine attribute is removed (see the [README](../README.md#download)). Because the signature changes on every build, macOS may ask again for access to folders such as Documents.

## What the shell does

- **Daemon:** ships inside the bundle. On launch the app uses whatever is already on port 7433 or starts its own, detached from the app: closing the window does not kill agents or terminals.
- **Updates:** if the daemon the app started is from an older version, it is replaced, unless an agent is working (the swap waits for the next launch, and the UI says which agents are holding it).
- **PATH:** an app opened from Finder cannot see `claude` or `gh`, so the daemon receives your login shell's PATH.
- **Token:** the shell reads `~/.aidle/token` and hands it to the UI. The daemon accepts the WebView origin with CORS (see [api.md](../docs/api.md)).
- **Notifications:** the UI asks and the shell shows them (the WebView lacks the browser API). On the first one, macOS asks whether Aidle may notify you. Sounds come from the UI.
- **System:** native folder picker when adding a repository, links in the default browser and a title bar that matches the UI theme.

Daemon files: `~/.aidle/daemon.log` (output) and `~/.aidle/daemon.json` (PID and version the app started). To stop the daemon: `kill $(lsof -ti tcp:7433 -sTCP:LISTEN)`; agents in the middle of a turn keep running, each in an `aidle-daemon __agent-host` process (`pkill -f __agent-host` ends them).

`AIDLE_PORT`, `AIDLE_DATA_DIR` and `AIDLE_WORKSPACES_DIR` also apply to the app.

## Missing (M4)

Menu bar icon, auto-update, signed installers and validation on Windows and Linux.

## Versions

The shell is a separate Cargo workspace, so CI and `cargo test` at the root do not need the UI libraries. `tauri-plugin-dialog` is pinned to 2.8 because 2.9 requires Rust 1.94.
