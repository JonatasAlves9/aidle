// SPDX-License-Identifier: AGPL-3.0-or-later
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::{
    NewRoutineRun, Result, Routine, RoutineRun, RoutineSpec, Store, StoreError, new_id, now_ms,
    parse_col,
};

const COLS: &str = "id, name, prompt, repository_id, time_of_day, days, mode, model, enabled, \
                    allowed_rules, next_run_at, created_at";

const RUN_SELECT: &str = "SELECT r.id, r.routine_id, r.workspace_id, w.name, w.state, \
     r.session_id, s.state, r.started_at, r.late, r.quiet, r.error, r.reply \
     FROM routine_runs r \
     LEFT JOIN workspaces w ON w.id = r.workspace_id \
     LEFT JOIN sessions s ON s.id = r.session_id";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Routine> {
    Ok(Routine {
        id: r.get(0)?,
        name: r.get(1)?,
        prompt: r.get(2)?,
        repository_id: r.get(3)?,
        time_of_day: r.get(4)?,
        days: r.get(5)?,
        mode: parse_col(6, &r.get::<_, String>(6)?)?,
        model: r.get(7)?,
        enabled: r.get(8)?,
        // um JSON estragado só perde as regras: o agente volta a perguntar
        allowed_rules: serde_json::from_str(&r.get::<_, String>(9)?).unwrap_or_default(),
        next_run_at: r.get(10)?,
        created_at: r.get(11)?,
    })
}

fn run_from_row(r: &Row<'_>) -> rusqlite::Result<RoutineRun> {
    let workspace_state: Option<String> = r.get(4)?;
    let session_state: Option<String> = r.get(6)?;
    Ok(RoutineRun {
        id: r.get(0)?,
        routine_id: r.get(1)?,
        workspace_id: r.get(2)?,
        workspace_name: r.get(3)?,
        workspace_state: workspace_state.map(|s| parse_col(4, &s)).transpose()?,
        session_id: r.get(5)?,
        session_state: session_state.map(|s| parse_col(6, &s)).transpose()?,
        started_at: r.get(7)?,
        late: r.get(8)?,
        quiet: r.get(9)?,
        error: r.get(10)?,
        reply: r.get(11)?,
    })
}

fn missing(id: &str) -> StoreError {
    StoreError::NotFound {
        entity: "routine",
        id: id.into(),
    }
}

fn fetch(conn: &Connection, id: &str) -> Result<Routine> {
    conn.query_row(
        &format!("SELECT {COLS} FROM routines WHERE id = ?1"),
        [id],
        from_row,
    )
    .optional()?
    .ok_or_else(|| missing(id))
}

impl Store {
    pub fn create_routine(&self, spec: RoutineSpec) -> Result<Routine> {
        let id = new_id();
        let conn = self.lock();
        conn.execute(
            "INSERT INTO routines (id, name, prompt, repository_id, time_of_day, days, mode, \
             model, enabled, next_run_at, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                id,
                spec.name,
                spec.prompt,
                spec.repository_id,
                spec.time_of_day,
                spec.days,
                spec.mode.as_str(),
                spec.model,
                spec.enabled,
                spec.next_run_at,
                now_ms()
            ],
        )?;
        fetch(&conn, &id)
    }

    /// Troca o que o usuário escolhe; as regras permitidas só mudam por
    /// [`set_routine_rules`](Self::set_routine_rules).
    pub fn update_routine(&self, id: &str, spec: RoutineSpec) -> Result<Routine> {
        let conn = self.lock();
        conn.execute(
            "UPDATE routines SET name = ?2, prompt = ?3, repository_id = ?4, time_of_day = ?5, \
             days = ?6, mode = ?7, model = ?8, enabled = ?9, next_run_at = ?10 WHERE id = ?1",
            params![
                id,
                spec.name,
                spec.prompt,
                spec.repository_id,
                spec.time_of_day,
                spec.days,
                spec.mode.as_str(),
                spec.model,
                spec.enabled,
                spec.next_run_at
            ],
        )?;
        fetch(&conn, id)
    }

    pub fn get_routine(&self, id: &str) -> Result<Routine> {
        fetch(&self.lock(), id)
    }

    pub fn list_routines(&self) -> Result<Vec<Routine>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLS} FROM routines ORDER BY name COLLATE NOCASE, id"
        ))?;
        Ok(stmt
            .query_map([], from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Apaga a rotina e o registro das execuções. Os workspaces criados ficam.
    pub fn delete_routine(&self, id: &str) -> Result<()> {
        if self
            .lock()
            .execute("DELETE FROM routines WHERE id = ?1", [id])?
            == 0
        {
            return Err(missing(id));
        }
        Ok(())
    }

    pub fn set_routine_next_run(&self, id: &str, next_run_at: Option<i64>) -> Result<()> {
        self.lock().execute(
            "UPDATE routines SET next_run_at = ?2 WHERE id = ?1",
            params![id, next_run_at],
        )?;
        Ok(())
    }

    pub fn set_routine_rules(&self, id: &str, rules: &[String]) -> Result<Routine> {
        let json = serde_json::to_string(rules)?;
        let conn = self.lock();
        conn.execute(
            "UPDATE routines SET allowed_rules = ?2 WHERE id = ?1",
            params![id, json],
        )?;
        fetch(&conn, id)
    }

    /// A rotina que abriu a sessão, se foi uma rotina.
    pub fn routine_for_session(&self, session_id: &str) -> Result<Option<Routine>> {
        let conn = self.lock();
        Ok(conn
            .query_row(
                &format!(
                    "SELECT {COLS} FROM routines WHERE id = \
                     (SELECT routine_id FROM routine_runs WHERE session_id = ?1)"
                ),
                [session_id],
                from_row,
            )
            .optional()?)
    }

    pub fn create_routine_run(&self, new: NewRoutineRun) -> Result<String> {
        let id = new_id();
        self.lock().execute(
            "INSERT INTO routine_runs (id, routine_id, workspace_id, started_at, late, error) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                new.routine_id,
                new.workspace_id,
                now_ms(),
                new.late,
                new.error
            ],
        )?;
        Ok(id)
    }

    pub fn set_routine_run_session(&self, run_id: &str, session_id: &str) -> Result<()> {
        self.lock().execute(
            "UPDATE routine_runs SET session_id = ?2 WHERE id = ?1",
            params![run_id, session_id],
        )?;
        Ok(())
    }

    pub fn set_routine_run_quiet(&self, run_id: &str, reply: &str) -> Result<()> {
        self.lock().execute(
            "UPDATE routine_runs SET quiet = 1, reply = ?2 WHERE id = ?1",
            params![run_id, reply],
        )?;
        Ok(())
    }

    pub fn fail_routine_run(&self, run_id: &str, error: &str) -> Result<()> {
        self.lock().execute(
            "UPDATE routine_runs SET error = ?2 WHERE id = ?1",
            params![run_id, error],
        )?;
        Ok(())
    }

    /// Execuções que não chegaram a abrir a conversa (o daemon saiu no meio do preparo).
    pub fn fail_unstarted_routine_runs(&self, error: &str) -> Result<usize> {
        Ok(self.lock().execute(
            "UPDATE routine_runs SET error = ?1 \
             WHERE session_id IS NULL AND workspace_id IS NOT NULL AND error IS NULL",
            [error],
        )?)
    }

    /// As execuções de uma rotina, da mais nova à mais antiga.
    pub fn list_routine_runs(&self, routine_id: &str, limit: u32) -> Result<Vec<RoutineRun>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!(
            "{RUN_SELECT} WHERE r.routine_id = ?1 ORDER BY r.id DESC LIMIT ?2"
        ))?;
        Ok(stmt
            .query_map(params![routine_id, limit], run_from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn count_routines_of_repository(&self, repository_id: &str) -> Result<u32> {
        Ok(self.lock().query_row(
            "SELECT COUNT(*) FROM routines WHERE repository_id = ?1",
            [repository_id],
            |r| r.get(0),
        )?)
    }
}
