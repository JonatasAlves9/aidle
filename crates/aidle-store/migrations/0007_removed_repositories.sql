-- Um repositório com workspaces arquivados sai da lista, mas fica no banco: o histórico em
-- "Finished" continua apontando para ele. Adicionar o mesmo caminho o traz de volta.
ALTER TABLE repositories ADD COLUMN removed_at INTEGER;
