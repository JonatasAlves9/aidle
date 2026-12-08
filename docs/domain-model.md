# Modelo de domínio

## Entidades

```
Project 1─* Repository 1─* Workspace 1─* Session 1─* SessionEvent
                              │
                              ├─* Terminal
                              ├─* DiffComment
                              └─* PullRequestLink
Section 1─* Workspace
```

- **Project** (opcional, V2): agrupa vários repositórios.
- **Repository**: caminho local, remoto, branch padrão, scripts e arquivos a copiar.
- **Workspace**: um worktree com branch própria. Tem `status` (coluna do quadro: `backlog`, `in_progress`, `review`, `done`), escolhido pelo usuário, e `state` (ciclo de vida do worktree: `creating`, `ready`, `failed`, `archived`), controlado pelo daemon. Arquivado é um `state`, não um `status`. Seção (sidebar) entra no M3.
- **Session**: um agente rodando num workspace. Estado: `idle`, `running`, `waiting_for_user`, `failed`, `archived`.
- **SessionEvent**: log append-only normalizado (ver tipos abaixo).
- **Terminal**: PTY associado a um workspace (kind: `shell`, `setup`, `run`).
- **DiffComment**: comentário em arquivo/linha, enviável ao agente.
- **PullRequestLink**: workspace ↔ PR (url, número, estado).
- **Section**: agrupamento visual da sidebar, definido pelo usuário.
- **Artifact** (V2): HTML gerado pelo agente, guardado em `.context/` do workspace.

## Schema SQLite

A fonte de verdade é `crates/aidle-store/migrations/`; o bloco abaixo é o rascunho original. **Diferenças já implementadas no M2:**

- `pull_request_links` entrou na migração `0004`; o PR atual é o ligado por último. `sections`, `terminals` e `diff_comments` ainda não existem (terminais vivem só na memória do daemon, e os comentários de diff só na UI até serem enviados). Por isso `workspaces.section_id` também não existe.
- `workspaces`: `UNIQUE (repository_id, name)` (a UI usa o nome como rota); `CHECK` em `status` e `state`; novas colunas `setup_step` (passos da criação já concluídos, para retomar de onde falhou) e `failed_step` (nome do passo que falhou).
- `sessions`: `CHECK` em `permission_mode` e `state`.
- `routines` e `routine_runs` entraram na migração `0006` (ver [api.md](api.md#rotinas)).
- `session_events`: gatilhos que rejeitam `UPDATE` e `DELETE` (o log é append-only). O `type` não tem `CHECK`, para novos tipos não exigirem migração.
- Migrações versionadas em `PRAGMA user_version`, só para frente. Um banco com versão maior que a conhecida é recusado.

Rascunho original:

```sql
CREATE TABLE repositories (
  id            TEXT PRIMARY KEY,           -- uuid
  name          TEXT NOT NULL,
  path          TEXT NOT NULL UNIQUE,
  remote_url    TEXT,
  default_branch TEXT NOT NULL DEFAULT 'main',
  setup_script  TEXT,
  run_script    TEXT,
  archive_script TEXT,
  copy_files    TEXT NOT NULL DEFAULT '[]', -- json array
  created_at    INTEGER NOT NULL
);

CREATE TABLE sections (
  id        TEXT PRIMARY KEY,
  name      TEXT NOT NULL,
  position  INTEGER NOT NULL
);

CREATE TABLE workspaces (
  id            TEXT PRIMARY KEY,
  repository_id TEXT NOT NULL REFERENCES repositories(id),
  section_id    TEXT REFERENCES sections(id),
  name          TEXT NOT NULL,
  branch        TEXT NOT NULL,
  base_branch   TEXT NOT NULL,
  path          TEXT NOT NULL UNIQUE,
  status        TEXT NOT NULL DEFAULT 'in_progress',
  port_base     INTEGER,
  state         TEXT NOT NULL DEFAULT 'creating', -- creating|ready|failed|archived
  failure_reason TEXT,
  created_at    INTEGER NOT NULL,
  archived_at   INTEGER
);

CREATE TABLE sessions (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL REFERENCES workspaces(id),
  agent         TEXT NOT NULL,              -- 'claude-code'
  model         TEXT,
  effort        TEXT,                       -- low|medium|high|xhigh|max; NULL = padrão
  permission_mode TEXT NOT NULL DEFAULT 'ask',
  agent_session_id TEXT,                    -- id interno do agente p/ retomar
  title         TEXT,
  state         TEXT NOT NULL DEFAULT 'idle',
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL
);

CREATE TABLE session_events (
  id          INTEGER PRIMARY KEY AUTOINCREMENT, -- ordem global, serve de lastEventId
  session_id  TEXT NOT NULL REFERENCES sessions(id),
  type        TEXT NOT NULL,   -- message|tool_use|tool_result|permission_request|usage|status|context|error
  payload     TEXT NOT NULL,   -- json
  created_at  INTEGER NOT NULL
);
CREATE INDEX idx_events_session ON session_events(session_id, id);

CREATE TABLE terminals (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL REFERENCES workspaces(id),
  kind          TEXT NOT NULL,
  command       TEXT,
  state         TEXT NOT NULL,     -- running|exited
  exit_code     INTEGER,
  created_at    INTEGER NOT NULL
);

CREATE TABLE diff_comments (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL REFERENCES workspaces(id),
  file_path     TEXT NOT NULL,
  line          INTEGER,
  side          TEXT,              -- old|new
  body          TEXT NOT NULL,
  sent_to_session_id TEXT REFERENCES sessions(id),
  resolved      INTEGER NOT NULL DEFAULT 0,
  created_at    INTEGER NOT NULL
);

CREATE TABLE pull_request_links (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL REFERENCES workspaces(id),
  url           TEXT NOT NULL,
  number        INTEGER,
  state         TEXT,              -- open|merged|closed
  UNIQUE (workspace_id, url)
);
```

## Eventos de sessão

`session_events.type` e o `payload` (JSON, camelCase):

| type | payload |
|---|---|
| `user_message` | `text` |
| `assistant_message` | `text`, `messageId` (`null` no texto parcial de um turno interrompido) |
| `tool_use` | `toolUseId`, `name`, `input` |
| `tool_result` | `toolUseId`, `isError`, `content` |
| `permission_request` | `requestId`, `toolName`, `input`, `description`, `suggestions` |
| `permission_resolved` | `requestId`, `decision` (`allow`, `deny`, `always`, `expired`), `answers` (só ao responder uma pergunta) |
| `usage` | `ok`, `turnCostUsd`, `inputTokens`, `outputTokens`, `cacheReadTokens`, `cacheCreationTokens`, `contextTokens`, `contextWindow`, `limits` (`fiveHour`, `sevenDay`: de 0 a 1), `apiKeySource` (`none` numa assinatura), `mcpServers` (`name`, `status`, `tools`). Os cinco últimos podem vir `null` |
| `context` | `kind` (`compacted` ou `cleared`); numa compactação, `automatic`, `preTokens` e `postTokens` (a estimativa do agente). Vem de `/compact` e `/clear`, que são mensagens comuns |
| `status` | `state` (`cancelled`, `interrupted`) |
| `error` | `message` |

- `expired` marca um pedido que ficou sem resposta porque o processo do agente morreu (cancelamento, queda ou reinício do daemon): o agente retomado com `--resume` não o enxerga mais.
- A decisão de uma permissão é um evento próprio, para a UI reconstruir "permitido/negado" depois de recarregar.
- Deltas de texto em streaming **não são gravados** um a um: vão pelo WebSocket (`session.delta`), e a mensagem completa vem depois como `assistant_message`. Se o turno é interrompido antes disso (Stop ou queda do agente), o daemon grava o que já tinha chegado. No reinício do daemon o parcial se perde.
- O histórico (`GET /history`) soma o uso dos eventos `usage` por sessão (view `session_metrics`). Excluir uma sessão apaga a conversa e guarda os números em `deleted_session_metrics`. Continuar num workspace marca o PR antigo como `unlinked`, sem apagar.
- O custo de uma sessão é a soma de `turnCostUsd` dos eventos `usage`. O `total_cost_usd` do Claude Code é acumulado por processo; o adapter grava a diferença (ver `docs/spikes/m1-claude-stream.md`).
- `session_events.id` é global e crescente: serve de `lastEventId`. Eventos de workspace (`workspace.updated`) não são persistidos; ao reconectar, o cliente busca o snapshot por REST.

## Máquinas de estado

**Workspace.state:** `creating → ready → archived`, com `creating → failed` e `failed → creating` (retomada). A criação roda em etapas (worktree, copy, setup): `setup_step` conta as concluídas, e `failed_step` e `failure_reason` dizem onde e por que parou. Arquivar um workspace arquiva as sessões dele.

**Session.state:** `idle ⇄ running`, `running → waiting_for_user` (permissão ou pergunta), `running → failed`, qualquer um `→ archived`. Na partida do daemon, `running` e `waiting_for_user` voltam a `idle` (não há mais processo vivo; a conversa continua com `--resume`).

**Nomes na UI:** a UI mostra `waiting_for_user` como "Waiting for you", e o modo de permissão `accept-edits` corresponde a `acceptEdits` na CLI do Claude Code (`auto` é igual nos dois). O mapeamento é feito na borda (API e adapter).

## Convenções

- IDs: UUID v7 (ordenável por tempo).
- Tempos: epoch em milissegundos, UTC.
- Eventos de sessão nunca são editados, só anexados. A única exceção é excluir a sessão inteira, que leva a conversa junto.
