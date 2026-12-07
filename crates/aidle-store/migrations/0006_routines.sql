-- Rotinas: um prompt com horário. Cada execução abre um workspace e uma sessão normais.
CREATE TABLE routines (
  id            TEXT PRIMARY KEY,
  name          TEXT NOT NULL,
  prompt        TEXT NOT NULL,
  -- NULL: roda no repositório vazio que o daemon mantém
  repository_id TEXT REFERENCES repositories(id),
  -- minutos desde a meia-noite, na hora local
  time_of_day   INTEGER NOT NULL CHECK (time_of_day BETWEEN 0 AND 1439),
  -- bits dos dias da semana: 1 = segunda ... 64 = domingo
  days          INTEGER NOT NULL CHECK (days BETWEEN 1 AND 127),
  mode          TEXT NOT NULL CHECK (mode IN ('confirm', 'auto')),
  model         TEXT,
  enabled       INTEGER NOT NULL DEFAULT 1,
  allowed_rules TEXT NOT NULL DEFAULT '[]', -- json: regras de "permitir sempre"
  next_run_at   INTEGER,                    -- NULL quando pausada
  created_at    INTEGER NOT NULL
);

CREATE TABLE routine_runs (
  id           TEXT PRIMARY KEY,
  routine_id   TEXT NOT NULL REFERENCES routines(id) ON DELETE CASCADE,
  workspace_id TEXT REFERENCES workspaces(id), -- NULL: execução pulada ou que nem começou
  session_id   TEXT,                           -- sem FK: a conversa pode ser excluída
  started_at   INTEGER NOT NULL,
  late         INTEGER NOT NULL DEFAULT 0,     -- rodou depois do horário (máquina desligada)
  quiet        INTEGER NOT NULL DEFAULT 0,     -- nada a fazer: arquivada sozinha
  reply        TEXT,                           -- o que o agente disse numa execução arquivada
  error        TEXT
);
CREATE INDEX idx_routine_runs ON routine_runs(routine_id, id);
CREATE INDEX idx_routine_runs_session ON routine_runs(session_id);
