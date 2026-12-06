# Contribuindo

Projeto privado por enquanto (licença e CLA ainda não definidos, ver ADR 0004 e 0005). Não aceite contribuições externas antes disso.

## Pré-requisitos
- Rust estável (instalado automaticamente pelo `rust-toolchain.toml` via rustup)
- Node 22+ e pnpm
- `claude` (Claude Code) no PATH, autenticado, para rodar o spike M1

## Estrutura
| Pasta | Conteúdo |
|---|---|
| `crates/aidle-daemon` | Daemon headless (API local, orquestração) |
| `crates/aidle-store` | Armazenamento SQLite e migrações |
| `crates/aidle-agent` | Adapter do Claude Code (stream-json) e agente falso para testes |
| `crates/aidle-git` | Worktrees git, cópia de arquivos e execução de scripts |
| `ui/` | UI web (Vite + React + TypeScript) |
| `desktop/` | Shell Tauri (a fazer, M4) |
| `spikes/` | Experimentos descartáveis, fora do workspace Cargo |
| `docs/` | Arquitetura, modelo de domínio, roadmap, ADRs |

## Desenvolvimento
```sh
# daemon (porta 7433, ou AIDLE_PORT=0 para uma porta livre)
cargo run -p aidle-daemon

# UI, em outro terminal (faz proxy de /api para o daemon)
cd ui && pnpm install && pnpm dev
```

## Checagens (as mesmas do CI)
```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd ui && pnpm lint && pnpm build
```

## Convenções
- Compatível com macOS, Linux e Windows desde o início: nada de caminhos com separador fixo nem `sh` hardcoded.
- O daemon escuta só em `127.0.0.1`.
- Decisões de arquitetura novas viram um ADR em `docs/adr/`.
