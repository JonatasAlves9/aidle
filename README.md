# Aidle

Orquestrador open source para rodar vários agentes de código em paralelo, cada um isolado num git worktree.

> Status: núcleo local do M2 pronto (daemon e UI), validado só no macOS. Veja `docs/roadmap.md`.

## Decisões já tomadas

| Tema | Decisão |
|---|---|
| Plataformas | macOS, Linux e Windows desde o início |
| Arquitetura | Daemon headless + UI web (o desktop é só um shell) |
| Shell desktop | Tauri |
| Agente inicial | Claude Code (outros via adapters, depois) |
| Licença | Adiada. Projeto privado por enquanto (ver ADR 0004 e 0005) |
| Daemon | Rust (ver ADR 0003) |
| Nome | Aidle |
| Modelo de negócio | Núcleo aberto + serviços/planos pagos (ver ADR 0005) |

## Estrutura

| Pasta | Conteúdo |
|---|---|
| `crates/aidle-daemon` | Daemon headless (Rust) |
| `ui/` | UI web (Vite + React + TS) |
| `desktop/` | App desktop, um shell Tauri ([como gerar](desktop/README.md)) |
| `spikes/` | Experimentos descartáveis |
| `docs/` | Design, roadmap e ADRs |

Para rodar e testar, veja [`CONTRIBUTING.md`](CONTRIBUTING.md).

## Documentação

- [`docs/architecture.md`](docs/architecture.md): componentes, processos e protocolos
- [`docs/domain-model.md`](docs/domain-model.md): entidades e schema SQLite
- [`docs/roadmap.md`](docs/roadmap.md): milestones
- [`docs/ui.md`](docs/ui.md): a UI web, o que ela faz e decisões de design
- [`docs/api.md`](docs/api.md): API local do daemon
- [`docs/spikes/m1-claude-stream.md`](docs/spikes/m1-claude-stream.md): resultado do spike do Claude Code
- [`docs/adr/`](docs/adr): registros de decisão

## Licença

Ainda não definida. O repositório é privado e não há arquivo `LICENSE`, então todos os direitos são reservados. A escolha foi adiada; as opções estudadas (AGPL + CLA, modelo de planos pagos) estão registradas em [ADR 0004](docs/adr/0004-license-agpl.md) e [ADR 0005](docs/adr/0005-business-model.md).
