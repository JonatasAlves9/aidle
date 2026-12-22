-- Seções da sidebar: grupos que o usuário cria. A ordem é a de criação (UUID v7).
CREATE TABLE sections (
  id   TEXT PRIMARY KEY,
  name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

ALTER TABLE workspaces ADD COLUMN section_id TEXT REFERENCES sections(id) ON DELETE SET NULL;
