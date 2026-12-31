-- Os avisos de tarefas que o daemon escreve ao conductor são `user_message` com
-- `source: task_update`: não são coisa que você disse, então saem do índice de busca.
DELETE FROM message_search WHERE rowid IN (
  SELECT id FROM session_events
  WHERE type = 'user_message' AND json_extract(payload, '$.source') = 'task_update');

DROP TRIGGER message_search_insert;
CREATE TRIGGER message_search_insert AFTER INSERT ON session_events
WHEN NEW.type IN ('user_message', 'assistant_message')
  AND json_extract(NEW.payload, '$.source') IS NOT 'task_update'
  AND trim(coalesce(json_extract(NEW.payload, '$.text'), '')) <> ''
BEGIN
  INSERT INTO message_search (rowid, text, session_id)
  VALUES (NEW.id, json_extract(NEW.payload, '$.text'), NEW.session_id);
END;
