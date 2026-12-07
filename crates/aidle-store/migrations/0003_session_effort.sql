-- Esforço de raciocínio escolhido para a sessão (`claude --effort`). NULL: o padrão do agente.
ALTER TABLE sessions ADD COLUMN effort TEXT;
