-- M2: repositórios, workspaces, sessões e eventos de sessão.
-- Seções, terminais, comentários de diff e PRs entram em migrações próprias (M3/M4).

CREATE TABLE repositories (
  id             TEXT PRIMARY KEY,                 -- uuid v7
  name           TEXT NOT NULL,
  path           TEXT NOT NULL UNIQUE,
  remote_url     TEXT,
  default_branch TEXT NOT NULL DEFAULT 'main',
  setup_script   TEXT,
  run_script     TEXT,
  archive_script TEXT,
  copy_files     TEXT NOT NULL DEFAULT '[]',       -- json array
  created_at     INTEGER NOT NULL                  -- epoch ms, UTC
);

CREATE TABLE workspaces (
  id             TEXT PRIMARY KEY,
  repository_id  TEXT NOT NULL REFERENCES repositories(id),
  name           TEXT NOT NULL,
  branch         TEXT NOT NULL,
  base_branch    TEXT NOT NULL,
  path           TEXT NOT NULL UNIQUE,
  status         TEXT NOT NULL DEFAULT 'in_progress'
                 CHECK (status IN ('backlog', 'in_progress', 'review', 'done')),
  state          TEXT NOT NULL DEFAULT 'creating'
                 CHECK (state IN ('creating', 'ready', 'failed', 'archived')),
  port_base      INTEGER,
  setup_step     INTEGER NOT NULL DEFAULT 0,       -- passos da criação já concluídos
  failed_step    TEXT,                             -- passo que falhou (state = 'failed')
  failure_reason TEXT,
  created_at     INTEGER NOT NULL,
  archived_at    INTEGER,
  UNIQUE (repository_id, name)
);
CREATE INDEX idx_workspaces_repo ON workspaces(repository_id);

CREATE TABLE sessions (
  id               TEXT PRIMARY KEY,
  workspace_id     TEXT NOT NULL REFERENCES workspaces(id),
  agent            TEXT NOT NULL,                  -- 'claude-code'
  model            TEXT,
  permission_mode  TEXT NOT NULL DEFAULT 'ask'
                   CHECK (permission_mode IN ('ask', 'plan', 'accept-edits')),
  agent_session_id TEXT,                           -- id do agente, usado em --resume
  title            TEXT,
  state            TEXT NOT NULL DEFAULT 'idle'
                   CHECK (state IN ('idle', 'running', 'waiting_for_user', 'failed', 'archived')),
  created_at       INTEGER NOT NULL,
  updated_at       INTEGER NOT NULL
);
CREATE INDEX idx_sessions_workspace ON sessions(workspace_id);

-- Log append-only. `id` é a ordem global e serve de `lastEventId` no WebSocket.
CREATE TABLE session_events (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  session_id TEXT NOT NULL REFERENCES sessions(id),
  type       TEXT NOT NULL,
  payload    TEXT NOT NULL,                        -- json
  created_at INTEGER NOT NULL
);
CREATE INDEX idx_events_session ON session_events(session_id, id);

-- Garante que o log nunca seja editado nem apagado (docs/domain-model.md).
CREATE TRIGGER session_events_no_update BEFORE UPDATE ON session_events
BEGIN SELECT RAISE(ABORT, 'session_events é append-only'); END;
CREATE TRIGGER session_events_no_delete BEFORE DELETE ON session_events
BEGIN SELECT RAISE(ABORT, 'session_events é append-only'); END;
