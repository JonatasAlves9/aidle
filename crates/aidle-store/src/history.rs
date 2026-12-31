// SPDX-License-Identifier: AGPL-3.0-or-later
use rusqlite::params;

use crate::{PullRequestLink, Result, SessionMetrics, Store, WorkspaceHistory};

impl Store {
    /// Os workspaces que saíram (`archived`), o mais recente primeiro, com os PRs e o uso de
    /// cada sessão, inclusive das excluídas.
    pub fn workspace_history(&self) -> Result<Vec<WorkspaceHistory>> {
        let conn = self.lock();
        let mut workspaces = conn.prepare(
            "SELECT w.id, r.name, w.name, w.branch, w.base_branch, w.created_at, w.archived_at, w.status = 'done' \
             FROM workspaces w JOIN repositories r ON r.id = w.repository_id \
             WHERE w.state = 'archived' AND w.kind = 'work' ORDER BY w.archived_at DESC, w.id DESC",
        )?;
        let mut pulls = conn.prepare(
            "SELECT number, url, state FROM pull_request_links WHERE workspace_id = ?1 ORDER BY id",
        )?;
        // Sessão aberta e abandonada, sem título nem turno, não entra.
        let mut sessions = conn.prepare(
            "SELECT * FROM ( \
               SELECT * FROM session_metrics UNION ALL SELECT * FROM deleted_session_metrics \
             ) WHERE workspace_id = ?1 AND (turns > 0 OR title IS NOT NULL) ORDER BY session_id",
        )?;

        let mut out = workspaces
            .query_map([], |r| {
                Ok(WorkspaceHistory {
                    workspace_id: r.get(0)?,
                    repository_name: r.get(1)?,
                    name: r.get(2)?,
                    branch: r.get(3)?,
                    base_branch: r.get(4)?,
                    created_at: r.get(5)?,
                    finished_at: r.get(6)?,
                    completed: r.get(7)?,
                    pull_requests: Vec::new(),
                    sessions: Vec::new(),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for w in &mut out {
            w.pull_requests = pulls
                .query_map(params![w.workspace_id], |r| {
                    Ok(PullRequestLink {
                        number: r.get(0)?,
                        url: r.get(1)?,
                        state: r.get(2)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
            w.sessions = sessions
                .query_map(params![w.workspace_id], |r| {
                    Ok(SessionMetrics {
                        session_id: r.get(0)?,
                        title: r.get(2)?,
                        model: r.get(3)?,
                        created_at: r.get(4)?,
                        turns: r.get(5)?,
                        input_tokens: r.get(6)?,
                        output_tokens: r.get(7)?,
                        cache_read_tokens: r.get(8)?,
                        cache_creation_tokens: r.get(9)?,
                        cost_usd: r.get(10)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
        }
        Ok(out)
    }
}
