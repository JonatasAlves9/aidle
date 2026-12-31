-- Memória entre workspaces: ao começar uma conversa, trechos de conversas antigas do mesmo
-- repositório entram no contexto. Desligada por padrão, escolha de cada repositório.
ALTER TABLE repositories ADD COLUMN memory INTEGER NOT NULL DEFAULT 0;
