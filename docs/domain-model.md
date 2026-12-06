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
- **Workspace**: um worktree com branch própria. Tem status (`backlog`, `in_progress`, `review`, `done`, `archived`) e seção.
- **Session**: um agente rodando num workspace. Estado: `idle`, `running`, `waiting_for_user`, `failed`, `archived`.
- **SessionEvent**: log append-only normalizado (mensagem, tool call, resultado, pedido de permissão, uso de tokens).
- **Terminal**: PTY associado a um workspace (kind: `shell`, `setup`, `run`).
- **DiffComment**: comentário em arquivo/linha, enviável ao agente.
- **PullRequestLink**: workspace ↔ PR (url, número, estado).
- **Section**: agrupamento visual da sidebar, definido pelo usuário.
- **Artifact** (V2): HTML gerado pelo agente, guardado em `.context/` do workspace.

## Schema SQLite (rascunho)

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
  type        TEXT NOT NULL,   -- message|tool_use|tool_result|permission_request|usage|status|error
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

## Máquinas de estado

**Workspace.state:** `creating → ready → archived`, com `creating → failed`. Criação roda em etapas (worktree, copy, setup) e registra a etapa que falhou em `failure_reason`.

**Session.state:** `idle ⇄ running`, `running → waiting_for_user` (permissão ou pergunta), `running → failed`, qualquer um `→ archived`.

## Convenções

- IDs: UUID v7 (ordenável por tempo).
- Tempos: epoch em milissegundos, UTC.
- Eventos de sessão nunca são editados, só anexados.
