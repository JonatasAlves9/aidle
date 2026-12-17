-- Conteúdos de `aidle.json` que o usuário aprovou. Os scripts do arquivo vêm da branch, então
-- só rodam se o texto for exatamente um destes.
CREATE TABLE trusted_configs (
  repository_id TEXT NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
  content       TEXT NOT NULL,
  created_at    INTEGER NOT NULL,
  PRIMARY KEY (repository_id, content)
);
