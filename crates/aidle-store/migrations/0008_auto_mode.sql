-- Modo de permissão `auto`. O SQLite não altera um CHECK: a coluna é recriada.
ALTER TABLE sessions ADD COLUMN mode TEXT NOT NULL DEFAULT 'ask'
  CHECK (mode IN ('ask', 'plan', 'accept-edits', 'auto'));
UPDATE sessions SET mode = permission_mode;
ALTER TABLE sessions DROP COLUMN permission_mode;
ALTER TABLE sessions RENAME COLUMN mode TO permission_mode;
