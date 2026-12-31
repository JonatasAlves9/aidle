-- Busca de texto nas conversas: só o que você e o agente escreveram (não ferramentas nem
-- saídas), indexado com FTS5. O `rowid` é o `id` do evento, então apagar é direto.
-- `porter` junta variações do inglês (round, rounded, rounding); acento e maiúscula não contam.
CREATE VIRTUAL TABLE message_search USING fts5(
  text,
  session_id UNINDEXED,
  tokenize = 'porter unicode61 remove_diacritics 2'
);

INSERT INTO message_search (rowid, text, session_id)
SELECT id, json_extract(payload, '$.text'), session_id FROM session_events
WHERE type IN ('user_message', 'assistant_message')
  AND trim(coalesce(json_extract(payload, '$.text'), '')) <> '';

-- O log é só de anexar, então não há gatilho de UPDATE. O DELETE só acontece com a sessão.
CREATE TRIGGER message_search_insert AFTER INSERT ON session_events
WHEN NEW.type IN ('user_message', 'assistant_message')
  AND trim(coalesce(json_extract(NEW.payload, '$.text'), '')) <> ''
BEGIN
  INSERT INTO message_search (rowid, text, session_id)
  VALUES (NEW.id, json_extract(NEW.payload, '$.text'), NEW.session_id);
END;

CREATE TRIGGER message_search_delete AFTER DELETE ON session_events
WHEN OLD.type IN ('user_message', 'assistant_message')
BEGIN
  DELETE FROM message_search WHERE rowid = OLD.id;
END;
