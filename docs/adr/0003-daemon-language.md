# ADR 0003: Linguagem do daemon

Status: aceito (Rust confirmado pelo autor)

## Contexto
O daemon gerencia processos, PTY, git e SQLite, e é distribuído junto do app.

## Opções
- **Rust:** um binário, `portable-pty` cobre ConPTY, mesma toolchain do Tauri. Curva de aprendizado e iteração mais lenta.
- **Node/TS:** início mais rápido, e o Agent SDK da Anthropic é TS/Python. Distribuição exige empacotar o runtime. PTY nativo (`node-pty`) complica o build.

## Decisão
Rust. O spike M1 passa a validar só *como* falar com o Claude Code (CLI stream-json, ou um sidecar mínimo se o Agent SDK for necessário), não mais a linguagem do daemon.
