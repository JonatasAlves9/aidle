-- Histórico de atividades finalizadas: as métricas sobrevivem à sessão e ao worktree.

-- O que cada sessão gastou, somado dos eventos `usage`.
CREATE VIEW session_metrics AS
SELECT s.id AS session_id, s.workspace_id, s.title, s.model, s.created_at,
  COUNT(e.id) AS turns,
  COALESCE(SUM(json_extract(e.payload, '$.inputTokens')), 0) AS input_tokens,
  COALESCE(SUM(json_extract(e.payload, '$.outputTokens')), 0) AS output_tokens,
  COALESCE(SUM(json_extract(e.payload, '$.cacheReadTokens')), 0) AS cache_read_tokens,
  COALESCE(SUM(json_extract(e.payload, '$.cacheCreationTokens')), 0) AS cache_creation_tokens,
  COALESCE(SUM(json_extract(e.payload, '$.turnCostUsd')), 0.0) AS cost_usd
FROM sessions s LEFT JOIN session_events e ON e.session_id = s.id AND e.type = 'usage'
GROUP BY s.id;

-- Excluir uma sessão apaga a conversa; os números dela ficam aqui.
CREATE TABLE deleted_session_metrics (
  session_id            TEXT PRIMARY KEY,
  workspace_id          TEXT NOT NULL REFERENCES workspaces(id),
  title                 TEXT,
  model                 TEXT,
  created_at            INTEGER NOT NULL,
  turns                 INTEGER NOT NULL,
  input_tokens          INTEGER NOT NULL,
  output_tokens         INTEGER NOT NULL,
  cache_read_tokens     INTEGER NOT NULL,
  cache_creation_tokens INTEGER NOT NULL,
  cost_usd              REAL NOT NULL
);

-- Continuar num workspace solta o PR sem esquecer que ele existiu.
ALTER TABLE pull_request_links ADD COLUMN unlinked INTEGER NOT NULL DEFAULT 0;
