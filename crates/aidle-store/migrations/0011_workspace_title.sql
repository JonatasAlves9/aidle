-- Título de exibição do workspace. `name` vira pasta e branch e não muda; o título é só rótulo.
-- `title_pending` marca os de nome automático que ainda esperam a primeira mensagem.
ALTER TABLE workspaces ADD COLUMN title TEXT;
ALTER TABLE workspaces ADD COLUMN title_pending INTEGER NOT NULL DEFAULT 0;
