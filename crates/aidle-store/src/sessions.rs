// SPDX-License-Identifier: AGPL-3.0-or-later
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::{
    NewSession, Result, Session, SessionPatch, SessionState, Store, StoreError, new_id, now_ms,
    parse_col,
};

const COLS: &str = "id, workspace_id, agent, model, permission_mode, agent_session_id, title, \
                    state, created_at, updated_at, effort";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Session> {
    Ok(Session {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        agent: r.get(2)?,
        model: r.get(3)?,
        permission_mode: parse_col(4, &r.get::<_, String>(4)?)?,
        agent_session_id: r.get(5)?,
        title: r.get(6)?,
        state: parse_col(7, &r.get::<_, String>(7)?)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
        effort: r.get(10)?,
    })
}

fn fetch(conn: &Connection, id: &str) -> Result<Session> {
    conn.query_row(
        &format!("SELECT {COLS} FROM sessions WHERE id = ?1"),
        [id],
        from_row,
    )
    .optional()?
    .ok_or_else(|| StoreError::NotFound {
        entity: "session",
        id: id.into(),
    })
}

impl Store {
    pub fn create_session(&self, new: NewSession) -> Result<Session> {
        let id = new_id();
        let now = now_ms();
        let conn = self.lock();
        conn.execute(
            "INSERT INTO sessions (id, workspace_id, agent, model, permission_mode, title, \
             created_at, updated_at, effort) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8)",
            params![
                id,
                new.workspace_id,
                new.agent,
                new.model,
                new.permission_mode.as_str(),
                new.title,
                now,
                new.effort
            ],
        )?;
        fetch(&conn, &id)
    }

    pub fn get_session(&self, id: &str) -> Result<Session> {
        fetch(&self.lock(), id)
    }

    pub fn list_sessions(&self, workspace_id: &str) -> Result<Vec<Session>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLS} FROM sessions WHERE workspace_id = ?1 ORDER BY id"
        ))?;
        Ok(stmt
            .query_map([workspace_id], from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn list_all_sessions(&self) -> Result<Vec<Session>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!("SELECT {COLS} FROM sessions ORDER BY id"))?;
        Ok(stmt
            .query_map([], from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn update_session(&self, id: &str, patch: SessionPatch) -> Result<Session> {
        let conn = self.lock();
        let mut s = fetch(&conn, id)?;
        if let Some(v) = patch.model {
            s.model = v;
        }
        if let Some(v) = patch.effort {
            s.effort = v;
        }
        if let Some(v) = patch.permission_mode {
            s.permission_mode = v;
        }
        if let Some(v) = patch.title {
            s.title = v;
        }
        s.updated_at = now_ms();
        conn.execute(
            "UPDATE sessions SET model = ?2, permission_mode = ?3, title = ?4, updated_at = ?5, \
             effort = ?6 WHERE id = ?1",
            params![
                id,
                s.model,
                s.permission_mode.as_str(),
                s.title,
                s.updated_at,
                s.effort
            ],
        )?;
        Ok(s)
    }

    /// Muda o estado. `archived` é terminal: uma escrita atrasada não "desarquiva" a sessão.
    pub fn set_session_state(&self, id: &str, state: SessionState) -> Result<Session> {
        let conn = self.lock();
        conn.execute(
            "UPDATE sessions SET state = ?2, updated_at = ?3 WHERE id = ?1 AND state <> 'archived'",
            params![id, state.as_str(), now_ms()],
        )?;
        fetch(&conn, id) // `NotFound` se não existe
    }

    /// Guarda o id do agente para retomar com `--resume`.
    pub fn set_agent_session_id(&self, id: &str, agent_session_id: &str) -> Result<Session> {
        let conn = self.lock();
        if conn.execute(
            "UPDATE sessions SET agent_session_id = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, agent_session_id, now_ms()],
        )? == 0
        {
            return Err(StoreError::NotFound {
                entity: "session",
                id: id.into(),
            });
        }
        fetch(&conn, id)
    }

    /// Esquece o id do agente (a conversa anterior não pode mais ser retomada).
    pub fn clear_agent_session_id(&self, id: &str) -> Result<Session> {
        let conn = self.lock();
        if conn.execute(
            "UPDATE sessions SET agent_session_id = NULL, updated_at = ?2 WHERE id = ?1",
            params![id, now_ms()],
        )? == 0
        {
            return Err(StoreError::NotFound {
                entity: "session",
                id: id.into(),
            });
        }
        fetch(&conn, id)
    }

    /// Apaga a sessão e a conversa dela. O uso continua no histórico.
    pub fn delete_session(&self, id: &str) -> Result<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        // O gatilho do log só deixa apagar eventos de sessão arquivada.
        if tx.execute("UPDATE sessions SET state = 'archived' WHERE id = ?1", [id])? == 0 {
            return Err(StoreError::NotFound {
                entity: "session",
                id: id.into(),
            });
        }
        tx.execute(
            "INSERT INTO deleted_session_metrics \
             SELECT * FROM session_metrics WHERE session_id = ?1 AND turns > 0",
            [id],
        )?;
        tx.execute("DELETE FROM session_events WHERE session_id = ?1", [id])?;
        tx.execute("DELETE FROM sessions WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    /// Reconciliação na partida do daemon: sessões `running` ou `waiting_for_user` não têm mais
    /// processo vivo, então voltam a `idle` (retomam com `--resume`). Devolve as afetadas.
    pub fn reset_live_sessions(&self) -> Result<Vec<Session>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!(
            "UPDATE sessions SET state = 'idle', updated_at = ?1 \
             WHERE state IN ('running', 'waiting_for_user') RETURNING {COLS}"
        ))?;
        Ok(stmt
            .query_map([now_ms()], from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }
}
