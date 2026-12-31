-- Mensagens que o daemon escreve em nome do usuário (`source`: `task_update` e `auto_compact`)
-- não são coisa que você disse. A 0016 tirava só as primeiras; agora saem todas as que têm
-- `source`, inclusive o `/compact` automático do conductor.
DELETE FROM message_search WHERE rowid IN (
  SELECT id FROM session_events
  WHERE type = 'user_message' AND json_extract(payload, '$.source') IS NOT NULL);

DROP TRIGGER message_search_insert;
CREATE TRIGGER message_search_insert AFTER INSERT ON session_events
WHEN NEW.type IN ('user_message', 'assistant_message')
  AND json_extract(NEW.payload, '$.source') IS NULL
  AND trim(coalesce(json_extract(NEW.payload, '$.text'), '')) <> ''
BEGIN
  INSERT INTO message_search (rowid, text, session_id)
  VALUES (NEW.id, json_extract(NEW.payload, '$.text'), NEW.session_id);
END;
