-- Pull requests ligados a um workspace (docs/domain-model.md). O mais recente é o atual.
CREATE TABLE pull_request_links (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL REFERENCES workspaces(id),
  url           TEXT NOT NULL,
  number        INTEGER NOT NULL,
  state         TEXT NOT NULL,     -- open|merged|closed
  UNIQUE (workspace_id, url)
);
