// SPDX-License-Identifier: AGPL-3.0-or-later
use rusqlite::{Row, params};

use crate::{EventType, Result, SessionEvent, Store, StoreError, now_ms, parse_col};

const COLS: &str = "id, session_id, type, payload, created_at";

fn from_row(r: &Row<'_>) -> rusqlite::Result<SessionEvent> {
    let payload: String = r.get(3)?;
    Ok(SessionEvent {
        id: r.get(0)?,
        session_id: r.get(1)?,
        event_type: parse_col::<EventType>(2, &r.get::<_, String>(2)?)?,
        payload: serde_json::from_str(&payload).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(3, rusqlite::types::Type::Text, Box::new(e))
        })?,
        created_at: r.get(4)?,
    })
}

impl Store {
    /// Anexa um evento ao log da sessão e devolve-o com o `id` global.
    pub fn append_event(
        &self,
        session_id: &str,
        event_type: EventType,
        payload: &serde_json::Value,
    ) -> Result<SessionEvent> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let now = now_ms();
        let touched = tx.execute(
            "UPDATE sessions SET updated_at = ?2 WHERE id = ?1",
            params![session_id, now],
        )?;
        if touched == 0 {
            return Err(StoreError::NotFound {
                entity: "session",
                id: session_id.into(),
            });
        }
        tx.execute(
            "INSERT INTO session_events (session_id, type, payload, created_at) \
             VALUES (?1, ?2, ?3, ?4)",
            params![
                session_id,
                event_type.as_str(),
                serde_json::to_string(payload)?,
                now
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(SessionEvent {
            id,
            session_id: session_id.into(),
            event_type,
            payload: payload.clone(),
            created_at: now,
        })
    }

    /// Eventos de uma sessão com `id > after_id`, em ordem. `after_id = 0` lê desde o início.
    pub fn list_events(
        &self,
        session_id: &str,
        after_id: i64,
        limit: u32,
    ) -> Result<Vec<SessionEvent>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLS} FROM session_events WHERE session_id = ?1 AND id > ?2 \
             ORDER BY id LIMIT ?3"
        ))?;
        Ok(stmt
            .query_map(params![session_id, after_id, limit], from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Eventos de todas as sessões com `id > after_id`: base do replay do WebSocket.
    pub fn list_events_after(&self, after_id: i64, limit: u32) -> Result<Vec<SessionEvent>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLS} FROM session_events WHERE id > ?1 ORDER BY id LIMIT ?2"
        ))?;
        Ok(stmt
            .query_map(params![after_id, limit], from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Pedidos de permissão sem `permission_resolved` correspondente, do mais antigo ao mais novo.
    pub fn pending_permission_requests(&self, session_id: &str) -> Result<Vec<SessionEvent>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT e.id, e.session_id, e.type, e.payload, e.created_at FROM session_events e \
             WHERE e.session_id = ?1 AND e.type = 'permission_request' AND NOT EXISTS ( \
               SELECT 1 FROM session_events r WHERE r.session_id = e.session_id \
                 AND r.type = 'permission_resolved' \
                 AND json_extract(r.payload, '$.requestId') = json_extract(e.payload, '$.requestId')) \
             ORDER BY e.id",
        )?;
        Ok(stmt
            .query_map([session_id], from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// A última mensagem do agente na sessão, se houver alguma com texto.
    pub fn last_assistant_message(&self, session_id: &str) -> Result<Option<SessionEvent>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLS} FROM session_events WHERE session_id = ?1 AND type = 'assistant_message' \
             AND trim(coalesce(json_extract(payload, '$.text'), '')) <> '' ORDER BY id DESC LIMIT 1"
        ))?;
        Ok(stmt.query_map([session_id], from_row)?.next().transpose()?)
    }

    /// Maior `id` já gravado (0 se vazio).
    pub fn last_event_id(&self) -> Result<i64> {
        Ok(self
            .lock()
            .query_row("SELECT COALESCE(MAX(id), 0) FROM session_events", [], |r| {
                r.get(0)
            })?)
    }

    /// Custo da sessão em USD: soma de `turnCostUsd` dos eventos `usage`. O `total_cost_usd` do
    /// Claude Code é acumulado por processo, então o adapter grava a diferença (spike M1).
    pub fn session_cost_usd(&self, session_id: &str) -> Result<f64> {
        Ok(self.lock().query_row(
            "SELECT COALESCE(SUM(json_extract(payload, '$.turnCostUsd')), 0.0) \
             FROM session_events WHERE session_id = ?1 AND type = 'usage'",
            [session_id],
            |r| r.get(0),
        )?)
    }
}
