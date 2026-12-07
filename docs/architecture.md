# Arquitetura

## Visão geral

```
┌──────────────────────────┐   ┌─────────────────────────┐
│ Tauri shell (desktop)    │   │ Navegador (acesso remoto)│
│  └─ WebView → UI web     │   │  └─ UI web               │
└────────────┬─────────────┘   └────────────┬────────────┘
             │  HTTP (REST) + WebSocket (eventos)
             ▼
┌────────────────────────────────────────────────────────┐
│ Daemon (processo headless, uma instância por usuário)  │
│  ├─ API server (REST + WS, auth por token local)       │
│  ├─ Repo & Worktree manager   (git)                    │
│  ├─ Agent runner              (adapter Claude Code)    │
│  ├─ Terminal service          (PTY por workspace)      │
│  ├─ Script runner             (setup / run / archive)  │
│  ├─ Git/PR service            (git + gh)               │
│  ├─ Event bus                 (interno, fan-out p/ WS) │
│  ├─ Store                     (SQLite)                 │
│  └─ MCP server                (orquestração)           │
└────────────────────────────────────────────────────────┘
             │ spawn / stdio / PTY
             ▼
   claude (CLI)  ·  shells  ·  git  ·  gh
```

## Princípios

1. **O daemon é o produto.** Desktop e web são clientes. Fechar a janela não mata agentes.
2. **Local-first.** Dados em SQLite no disco do usuário. Sem telemetria obrigatória. Chaves do próprio usuário.
3. **Adapters finos.** O núcleo não conhece detalhes do Claude Code. Só a interface `AgentAdapter`.
4. **Eventos como fonte de verdade da UI.** A UI reconstrói o estado a partir de snapshot + stream de eventos.
5. **Multiplataforma desde o dia 1.** Nada de `sh` hardcoded, caminhos com separador fixo ou sandbox só de macOS sem fallback.

## Componentes

### Daemon

- **Linguagem sugerida: Rust.** Reaproveita o ecossistema do Tauri, um único binário, bom para PTY e processos. Alternativa: Node/TS, que acelera o início, mas piora a distribuição.
- Escuta em `127.0.0.1` por padrão, com token gerado na primeira execução (arquivo com permissão 0600). Acesso remoto é opt-in e exige TLS e autenticação (ver "Segurança").
- Pode ser instalado como serviço de usuário (launchd, systemd --user, Task Scheduler) ou iniciado pelo Tauri sob demanda.

### Repo & Worktree manager

- `git worktree add -b <branch> <dir> <base>` para criar, `git worktree remove` para arquivar.
- Diretório padrão: `~/<app>/workspaces/<repo>/<nome>`.
- Copia arquivos configurados (`.env` etc.) e roda o script de setup.
- Serializa operações git por repositório (mutex), porque os worktrees compartilham o `.git`.
- Usa `git` via CLI (mais compatível que libgit2 para worktrees).

### Agent runner

- Interface:

```ts
interface AgentAdapter {
  id: string                                  // "claude-code"
  start(opts: StartOpts): AgentProcess         // cwd, model, permission mode, resume id
  send(proc, message): void
  cancel(proc): void
  // emite eventos normalizados: message, tool_use, tool_result, permission_request, status, usage, error
}
```

- **Claude Code:** `claude -p --output-format stream-json --input-format stream-json` para sessão estruturada, com retomada via session id. Permissões tratadas pelo daemon e exibidas na UI. A alternativa é usar o Claude Agent SDK. Decidir num spike (ver roadmap M1).
- Cada sessão é um processo filho supervisionado. O daemon guarda o session id para retomar depois de reinício.
- Eventos são normalizados e gravados em `session_events` (append-only).

### Terminal service

- PTY por terminal (`portable-pty` em Rust, que cobre ConPTY no Windows).
- Saída em ring buffer, mais stream por WebSocket para o xterm.js.

### Script runner

- Scripts `setup`, `run` e `archive` definidos por repositório.
- Variáveis injetadas: `WORKSPACE_NAME`, `WORKSPACE_PATH`, `ROOT_PATH`, `BASE_BRANCH`, `PORT` (faixa alocada por workspace, para evitar conflito de portas).
- Shell escolhido por plataforma (`sh`/`bash` em Unix, PowerShell no Windows). Permitir `shell:` explícito na config.

### Git/PR service

- Diff do workspace contra a branch alvo (`git diff base...HEAD` mais alterações não commitadas).
- `gh` CLI para PR e CI no MVP. Octokit/API direta fica para depois.
- Conferência periódica dos PRs abertos, para um merge feito no GitHub mover o workspace para `done` sem a UI aberta (regras em [api.md](api.md#pull-requests)).
- Comentários de diff ficam no store e viram mensagens para o agente.

### Event bus e API

- REST para comandos e consultas, WebSocket para eventos. Rotas, mensagens e protocolo de reconexão em [api.md](api.md).
- Tipos TypeScript gerados dos DTOs em Rust (`ts-rs`). Um contrato OpenAPI pode vir depois, se houver clientes de fora.
- Reconexão: o cliente manda `lastEventId` e o daemon reenvia os eventos de sessão que faltaram.
- `terminal.output` e `diff.changed` entram no M3.

### MCP server (orquestração)

Exposto pelo daemon (HTTP/SSE e stdio) para que um agente controle o app:

`list_repositories`, `create_workspace`, `list_workspaces`, `create_session`, `send_session_message`, `wait_for_sessions`, `list_session_messages`, `archive_workspace`, `get_workspace_diff`.

É o que permite um agente "maestro" delegar trabalho a outros workspaces.

### UI web

- React + TypeScript + Vite. Estado: TanStack Query + store por eventos.
- xterm.js (terminal), Monaco ou CodeMirror merge view (diff), renderização de markdown e de tool calls.
- Layout: sidebar (repos → workspaces, por status), painel central (chat), painel lateral (diff, terminal, arquivos).

### Tauri shell

- Sobe (ou conecta ao) daemon, abre a WebView apontando para a UI, cuida de tray, notificações nativas, deep links e auto-update.
- Sem lógica de negócio.

## Configuração por repositório

> **No M2 a configuração vive só no banco** (tabela `repositories`, editada pela API e pela tela de Settings). O arquivo versionado abaixo é o plano para depois, como camada que sobrescreve o banco; o daemon ainda não o lê.

Arquivo versionado na raiz do repo (nome provisório `aidle.json`):

```json
{
  "scripts": {
    "setup": "pnpm install",
    "run": "pnpm dev --port $PORT",
    "archive": ""
  },
  "copy": [".env", ".env.local"],
  "baseBranch": "main"
}
```

Configurações pessoais e segredos ficam no store do usuário, não no repo.

## Segurança

- Agentes executam código arbitrário. Camadas:
  1. Modo de permissão do agente (plan / pergunta / auto-aceita) por sessão.
  2. Diretório de trabalho restrito ao worktree (best effort).
  3. Sandbox opcional: `sandbox-exec` (macOS), bubblewrap/landlock (Linux), container (todas). Windows no início só com container/WSL.
- API local: token obrigatório, bind em loopback, checagem de `Host` e `Origin` (proteção contra DNS rebinding e CSRF). Só a própria origem da UI entra, porque a API roda comandos (agente e terminal).
- Acesso remoto: só com TLS, tokens por dispositivo e opção de ficar atrás de proxy/túnel do próprio usuário.
- Segredos de integração no keychain do SO.

## Persistência e recuperação

- SQLite em modo WAL. Migrações versionadas.
- No restart, o daemon reconcilia: worktrees existentes, sessões marcadas como "running" sem processo vivo, terminais perdidos.

## Pontos em aberto

- Claude Code via CLI stream-json versus Agent SDK (spike M1).
- Rust versus Node para o daemon (ADR 0003 propõe Rust, a validar no spike).
- Windows: sandbox e comportamento de worktree com caminhos longos.
