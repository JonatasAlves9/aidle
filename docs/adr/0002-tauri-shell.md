# ADR 0002: Tauri as the desktop shell

Status: accepted

## Context
We need a lightweight cross-platform shell that hosts the web UI and starts the daemon.

## Decision
Tauri (Rust + the system WebView).

## Consequences
- (+) Small binaries, and a good fit with a Rust daemon.
- (−) WebViews differ by OS (WebKit, WebView2, WebKitGTK). The UI must be tested on all three.
- (−) Less ready-made ecosystem than Electron. Acceptable, since the shell has almost no logic.
