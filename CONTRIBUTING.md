# Contributing

Issues and suggestions are welcome. External pull requests are not being accepted for now, so please open an issue first.

## Prerequisites

- Stable Rust (installed automatically by rustup through `rust-toolchain.toml`)
- Node 22+ and pnpm
- `git` on your PATH (the tests create temporary repositories)
- `claude` (Claude Code) on your PATH and authenticated, to use sessions, the M1 spike and the `--ignored` tests

See the [README](README.md#repository-layout) for the repository layout.

## Development

```sh
# daemon (port 7433, or AIDLE_PORT=0 for a free one)
# data lives in ~/.aidle and worktrees in ~/aidle/workspaces
# (override with AIDLE_DATA_DIR, AIDLE_WORKSPACES_DIR, AIDLE_CLAUDE, AIDLE_GH; RUST_LOG sets the log level)
# open PRs are checked every 5 minutes (AIDLE_PR_CHECK_SECS, 0 disables it)
cargo run -p aidle-daemon

# UI, in another terminal (proxies /api to the daemon and injects the token)
cd ui && pnpm install && pnpm dev
```

## Checks (the same ones CI runs)

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd ui && pnpm lint && pnpm build
```

`cargo test` also regenerates the TypeScript types in `ui/src/api/generated/`; commit whatever changes (CI checks it).

The tests need neither `claude` nor `gh`: they use `aidle-fake-claude` and `aidle-fake-gh` (which logs `pr ...` calls to `.git/fake-gh-calls.log` in the test repository). To check the contract with the real agent (this spends tokens):

```sh
cargo test --workspace --test real_claude -- --ignored
```

## Conventions

- macOS, Linux and Windows from the start: no hardcoded path separators or `sh`.
- The daemon listens only on `127.0.0.1`.
- New architecture decisions become an ADR in `docs/adr/`.
- New source files start with `// SPDX-License-Identifier: AGPL-3.0-or-later`.
