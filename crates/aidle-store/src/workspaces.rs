// SPDX-License-Identifier: AGPL-3.0-or-later
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::{
    NewWorkspace, PullRequestLink, Result, SessionState, Store, StoreError, Workspace,
    WorkspaceFilter, WorkspaceKind, WorkspaceStatus, new_id, now_ms, parse_col,
};

const SELECT: &str = "SELECT w.id, repository_id, name, branch, base_branch, path, status, \
     w.state, port_base, setup_step, failed_step, failure_reason, created_at, archived_at, \
     p.number, p.url, p.state, section_id, title, kind, parent_session_id \
     FROM workspaces w LEFT JOIN pull_request_links p ON p.id = \
     (SELECT MAX(id) FROM pull_request_links WHERE workspace_id = w.id AND NOT unlinked)";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Workspace> {
    Ok(Workspace {
        id: r.get(0)?,
        repository_id: r.get(1)?,
        name: r.get(2)?,
        branch: r.get(3)?,
        base_branch: r.get(4)?,
        path: r.get(5)?,
        status: parse_col(6, &r.get::<_, String>(6)?)?,
        section_id: r.get(17)?,
        title: r.get(18)?,
        kind: parse_col(19, &r.get::<_, String>(19)?)?,
        parent_session_id: r.get(20)?,
        state: parse_col(7, &r.get::<_, String>(7)?)?,
        port_base: r.get(8)?,
        setup_step: r.get(9)?,
        failed_step: r.get(10)?,
        failure_reason: r.get(11)?,
        created_at: r.get(12)?,
        archived_at: r.get(13)?,
        pull_request: match r.get::<_, Option<i64>>(14)? {
            Some(number) => Some(PullRequestLink {
                number,
                url: r.get(15)?,
                state: r.get(16)?,
            }),
            None => None,
        },
    })
}

fn fetch(conn: &Connection, id: &str) -> Result<Workspace> {
    conn.query_row(&format!("{SELECT} WHERE w.id = ?1"), [id], from_row)
        .optional()?
        .ok_or_else(|| StoreError::NotFound {
            entity: "workspace",
            id: id.into(),
        })
}

/// Executa um `UPDATE` de um workspace e devolve a linha nova.
fn update(
    conn: &Connection,
    id: &str,
    sql: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<Workspace> {
    if conn.execute(sql, args)? == 0 {
        return Err(StoreError::NotFound {
            entity: "workspace",
            id: id.into(),
        });
    }
    fetch(conn, id)
}

impl Store {
    /// Cria o registro em `creating`, com nenhum passo concluído.
    pub fn create_workspace(&self, new: NewWorkspace) -> Result<Workspace> {
        self.create_workspace_as(new, WorkspaceKind::Work, None)
    }

    /// Como [`create_workspace`](Self::create_workspace), com o tipo e a sessão que o pediu.
    pub fn create_workspace_as(
        &self,
        new: NewWorkspace,
        kind: WorkspaceKind,
        parent_session_id: Option<&str>,
    ) -> Result<Workspace> {
        let id = new_id();
        let conn = self.lock();
        conn.execute(
            "INSERT INTO workspaces (id, repository_id, name, branch, base_branch, path, \
             port_base, title_pending, created_at, kind, parent_session_id) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                id,
                new.repository_id,
                new.name,
                new.branch,
                new.base_branch,
                new.path,
                new.port_base,
                new.title_pending,
                now_ms(),
                kind.as_str(),
                parent_session_id
            ],
        )?;
        fetch(&conn, &id)
    }

    /// O workspace do conductor em uso, se já foi criado.
    pub fn conductor_workspace(&self) -> Result<Option<Workspace>> {
        let conn = self.lock();
        Ok(conn
            .query_row(
                &format!("{SELECT} WHERE kind = 'conductor' AND w.state <> 'archived'"),
                [],
                from_row,
            )
            .optional()?)
    }

    pub fn get_workspace(&self, id: &str) -> Result<Workspace> {
        fetch(&self.lock(), id)
    }

    /// Mais antigos primeiro (UUID v7 ordena por tempo).
    pub fn list_workspaces(&self, filter: &WorkspaceFilter) -> Result<Vec<Workspace>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!(
            "{SELECT} WHERE (?1 IS NULL OR repository_id = ?1) \
             AND (?2 OR w.state <> 'archived') ORDER BY w.id"
        ))?;
        Ok(stmt
            .query_map(
                params![filter.repository_id, filter.include_archived],
                from_row,
            )?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Liga o PR ao workspace, ou atualiza o estado de um já ligado.
    pub fn link_pull_request(&self, id: &str, link: &PullRequestLink) -> Result<Workspace> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO pull_request_links (id, workspace_id, url, number, state) \
             VALUES (?1, ?2, ?3, ?4, ?5) \
             ON CONFLICT (workspace_id, url) DO UPDATE SET state = ?5",
            params![new_id(), id, link.url, link.number, link.state],
        )?;
        fetch(&conn, id)
    }

    /// Segue o trabalho numa branch nova: troca branch e base, solta o PR e volta para
    /// `in_progress`, numa transação.
    pub fn continue_workspace(&self, id: &str, branch: &str, base: &str) -> Result<Workspace> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE workspaces SET branch = ?2, base_branch = ?3, status = ?4 WHERE id = ?1",
            params![id, branch, base, WorkspaceStatus::InProgress.as_str()],
        )?;
        tx.execute(
            "UPDATE pull_request_links SET unlinked = 1 WHERE workspace_id = ?1",
            params![id],
        )?;
        tx.commit()?;
        fetch(&conn, id)
    }

    pub fn set_workspace_status(&self, id: &str, status: WorkspaceStatus) -> Result<Workspace> {
        let conn = self.lock();
        update(
            &conn,
            id,
            "UPDATE workspaces SET status = ?2 WHERE id = ?1",
            &[&id, &status.as_str()],
        )
    }

    /// Dá o título a um workspace de nome automático que ainda não tem um. `None` quando não havia
    /// o que fazer (o usuário nomeou, ou o título já saiu).
    pub fn set_workspace_title_if_pending(
        &self,
        id: &str,
        title: &str,
    ) -> Result<Option<Workspace>> {
        let conn = self.lock();
        let changed = conn.execute(
            "UPDATE workspaces SET title = ?2, title_pending = 0 WHERE id = ?1 AND title_pending = 1",
            params![id, title],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        fetch(&conn, id).map(Some)
    }

    pub fn set_workspace_section(&self, id: &str, section: Option<&str>) -> Result<Workspace> {
        let conn = self.lock();
        update(
            &conn,
            id,
            "UPDATE workspaces SET section_id = ?2 WHERE id = ?1",
            &[&id, &section],
        )
    }

    /// Registra que `done` passos da criação terminaram. O estado continua `creating`.
    pub fn mark_workspace_step(&self, id: &str, done: i64) -> Result<Workspace> {
        let conn = self.lock();
        update(
            &conn,
            id,
            "UPDATE workspaces SET state = 'creating', setup_step = ?2, failed_step = NULL, \
             failure_reason = NULL WHERE id = ?1 AND state IN ('creating', 'failed')",
            &[&id, &done],
        )
    }

    /// Volta de `failed` para `creating`, mantendo `setup_step` (retomada do passo que falhou).
    pub fn mark_workspace_retrying(&self, id: &str) -> Result<Workspace> {
        let conn = self.lock();
        update(
            &conn,
            id,
            "UPDATE workspaces SET state = 'creating', failed_step = NULL, failure_reason = NULL \
             WHERE id = ?1 AND state = 'failed'",
            &[&id],
        )
    }

    pub fn mark_workspace_ready(&self, id: &str, total_steps: i64) -> Result<Workspace> {
        let conn = self.lock();
        update(
            &conn,
            id,
            "UPDATE workspaces SET state = 'ready', setup_step = ?2, failed_step = NULL, \
             failure_reason = NULL WHERE id = ?1 AND state = 'creating'",
            &[&id, &total_steps],
        )
    }

    pub fn mark_workspace_failed(&self, id: &str, step: &str, reason: &str) -> Result<Workspace> {
        let conn = self.lock();
        update(
            &conn,
            id,
            "UPDATE workspaces SET state = 'failed', failed_step = ?2, failure_reason = ?3 \
             WHERE id = ?1 AND state = 'creating'",
            &[&id, &step, &reason],
        )
    }

    /// Arquiva o workspace e todas as sessões dele, numa transação.
    pub fn archive_workspace(&self, id: &str) -> Result<Workspace> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let now = now_ms();
        let n = tx.execute(
            "UPDATE workspaces SET state = 'archived', archived_at = ?2 \
             WHERE id = ?1 AND state <> 'archived'",
            params![id, now],
        )?;
        if n > 0 {
            tx.execute(
                "UPDATE sessions SET state = ?2, updated_at = ?3 WHERE workspace_id = ?1",
                params![id, SessionState::Archived.as_str(), now],
            )?;
        }
        tx.commit()?;
        fetch(&conn, id)
    }
}
