# Contribuindo

Projeto privado por enquanto (licença e CLA ainda não definidos, ver ADR 0004 e 0005). Não aceite contribuições externas antes disso.

## Pré-requisitos
- Rust estável (instalado automaticamente pelo `rust-toolchain.toml` via rustup)
- Node 22+ e pnpm
- `git` no PATH (os testes criam repositórios temporários)
- `claude` (Claude Code) no PATH, autenticado, para usar sessões, o spike M1 e os testes `--ignored`

## Estrutura
| Pasta | Conteúdo |
|---|---|
| `crates/aidle-daemon` | Daemon headless (orquestração e [API local](docs/api.md)) |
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
# dados em ~/.aidle e worktrees em ~/aidle/workspaces
# (AIDLE_DATA_DIR, AIDLE_WORKSPACES_DIR, AIDLE_CLAUDE, AIDLE_GH sobrescrevem; RUST_LOG ajusta o log)
# PRs abertos são conferidos a cada 5 min (AIDLE_PR_CHECK_SECS, 0 desliga)
cargo run -p aidle-daemon

# UI, em outro terminal (faz proxy de /api para o daemon e injeta o token)
cd ui && pnpm install && pnpm dev
```

## Checagens (as mesmas do CI)
```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd ui && pnpm lint && pnpm build
```

`cargo test` também regera os tipos TypeScript em `ui/src/api/generated/`; versione o que mudar (o CI confere).

Os testes não precisam do `claude` nem do `gh`: usam o `aidle-fake-claude` e o `aidle-fake-gh` (que anota as chamadas `pr ...` em `.git/fake-gh-calls.log` do repositório de teste). Para o contrato com o agente real (gasta tokens):
```sh
cargo test --workspace --test real_claude -- --ignored
```

## Convenções
- Compatível com macOS, Linux e Windows desde o início: nada de caminhos com separador fixo nem `sh` hardcoded.
- O daemon escuta só em `127.0.0.1`.
- Decisões de arquitetura novas viram um ADR em `docs/adr/`.
