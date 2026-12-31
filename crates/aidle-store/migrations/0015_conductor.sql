-- Conversa geral que delega trabalho ("conductor"): um workspace de tipo próprio, no máximo um
-- não arquivado. `parent_session_id` marca os workspaces que uma sessão dele abriu; sem chave
-- estrangeira, para excluir a conversa não depender deles.
ALTER TABLE workspaces ADD COLUMN kind TEXT NOT NULL DEFAULT 'work' CHECK (kind IN ('work', 'conductor'));
ALTER TABLE workspaces ADD COLUMN parent_session_id TEXT;
CREATE UNIQUE INDEX idx_one_conductor ON workspaces(kind) WHERE kind = 'conductor' AND state <> 'archived';
