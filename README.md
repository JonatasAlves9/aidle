# Aidle

Orquestrador open source para rodar vários agentes de código em paralelo, cada um isolado num git worktree.

> Status: fase de design. Ainda não há código. Veja `docs/`.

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

## Documentação

- [`docs/architecture.md`](docs/architecture.md): componentes, processos e protocolos
- [`docs/domain-model.md`](docs/domain-model.md): entidades e schema SQLite
- [`docs/roadmap.md`](docs/roadmap.md): milestones
- [`docs/adr/`](docs/adr): registros de decisão

## Licença

Ainda não definida. O repositório é privado e não há arquivo `LICENSE`, então todos os direitos são reservados. A escolha foi adiada; as opções estudadas (AGPL + CLA, modelo de planos pagos) estão registradas em [ADR 0004](docs/adr/0004-license-agpl.md) e [ADR 0005](docs/adr/0005-business-model.md).
