-- O usuário pode excluir uma sessão inteira. O log continua sem edições, e as linhas só podem
-- ser apagadas junto com a sessão: ela é marcada como arquivada antes (docs/domain-model.md).
DROP TRIGGER session_events_no_delete;
CREATE TRIGGER session_events_no_delete BEFORE DELETE ON session_events
WHEN (SELECT state FROM sessions WHERE id = OLD.session_id) IS NOT 'archived'
BEGIN SELECT RAISE(ABORT, 'session_events é append-only'); END;
