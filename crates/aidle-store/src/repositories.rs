// SPDX-License-Identifier: AGPL-3.0-or-later
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::{
    NewRepository, Repository, RepositoryPatch, Result, Store, StoreError, new_id, now_ms,
};

const COLS: &str = "id, name, path, remote_url, default_branch, setup_script, run_script, \
                    archive_script, copy_files, created_at, memory, named_scripts";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Repository> {
    let copy_files: String = r.get(8)?;
    let named: String = r.get(11)?;
    Ok(Repository {
        id: r.get(0)?,
        name: r.get(1)?,
        path: r.get(2)?,
        remote_url: r.get(3)?,
        default_branch: r.get(4)?,
        setup_script: r.get(5)?,
        run_script: r.get(6)?,
        archive_script: r.get(7)?,
        copy_files: serde_json::from_str(&copy_files).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(8, rusqlite::types::Type::Text, Box::new(e))
        })?,
        created_at: r.get(9)?,
        memory: r.get(10)?,
        named_scripts: serde_json::from_str(&named).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(11, rusqlite::types::Type::Text, Box::new(e))
        })?,
    })
}

fn fetch(conn: &Connection, id: &str) -> Result<Repository> {
    conn.query_row(
        &format!("SELECT {COLS} FROM repositories WHERE id = ?1 AND removed_at IS NULL"),
        [id],
        from_row,
    )
    .optional()?
    .ok_or_else(|| StoreError::NotFound {
        entity: "repository",
        id: id.into(),
    })
}

impl Store {
    pub fn create_repository(&self, new: NewRepository) -> Result<Repository> {
        let id = new_id();
        let conn = self.lock();
        conn.execute(
            "INSERT INTO repositories (id, name, path, remote_url, default_branch, setup_script, \
             run_script, archive_script, copy_files, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                new.name,
                new.path,
                new.remote_url,
                new.default_branch.as_deref().unwrap_or("main"),
                new.setup_script,
                new.run_script,
                new.archive_script,
                serde_json::to_string(&new.copy_files)?,
                now_ms(),
            ],
        )?;
        fetch(&conn, &id)
    }

    pub fn get_repository(&self, id: &str) -> Result<Repository> {
        fetch(&self.lock(), id)
    }

    pub fn find_repository_by_path(&self, path: &str) -> Result<Option<Repository>> {
        Ok(self
            .lock()
            .query_row(
                &format!("SELECT {COLS} FROM repositories WHERE path = ?1 AND removed_at IS NULL"),
                [path],
                from_row,
            )
            .optional()?)
    }

    pub fn list_repositories(&self) -> Result<Vec<Repository>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLS} FROM repositories WHERE removed_at IS NULL \
             ORDER BY name COLLATE NOCASE, id"
        ))?;
        Ok(stmt
            .query_map([], from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn update_repository(&self, id: &str, patch: RepositoryPatch) -> Result<Repository> {
        let conn = self.lock();
        let mut r = fetch(&conn, id)?;
        if let Some(v) = patch.name {
            r.name = v;
        }
        if let Some(v) = patch.remote_url {
            r.remote_url = v;
        }
        if let Some(v) = patch.default_branch {
            r.default_branch = v;
        }
        if let Some(v) = patch.setup_script {
            r.setup_script = v;
        }
        if let Some(v) = patch.run_script {
            r.run_script = v;
        }
        if let Some(v) = patch.archive_script {
            r.archive_script = v;
        }
        if let Some(v) = patch.copy_files {
            r.copy_files = v;
        }
        if let Some(v) = patch.memory {
            r.memory = v;
        }
        if let Some(v) = patch.named_scripts {
            r.named_scripts = v;
        }
        conn.execute(
            "UPDATE repositories SET name = ?2, remote_url = ?3, default_branch = ?4, \
             setup_script = ?5, run_script = ?6, archive_script = ?7, copy_files = ?8, \
             memory = ?9, named_scripts = ?10 WHERE id = ?1",
            params![
                id,
                r.name,
                r.remote_url,
                r.default_branch,
                r.setup_script,
                r.run_script,
                r.archive_script,
                serde_json::to_string(&r.copy_files)?,
                r.memory,
                serde_json::to_string(&r.named_scripts)?,
            ],
        )?;
        Ok(r)
    }

    /// Guarda um conteúdo de `aidle.json` aprovado para o repositório. Idempotente.
    pub fn trust_config(&self, repository_id: &str, content: &str) -> Result<()> {
        self.lock().execute(
            "INSERT OR IGNORE INTO trusted_configs (repository_id, content, created_at) \
             VALUES (?1, ?2, ?3)",
            params![repository_id, content, crate::now_ms()],
        )?;
        Ok(())
    }

    pub fn is_config_trusted(&self, repository_id: &str, content: &str) -> Result<bool> {
        Ok(self.lock().query_row(
            "SELECT EXISTS (SELECT 1 FROM trusted_configs \
             WHERE repository_id = ?1 AND content = ?2)",
            params![repository_id, content],
            |r| r.get(0),
        )?)
    }

    /// Remove o repositório. Falha com `Constraint` se ainda houver workspaces não arquivados.
    /// Com workspaces arquivados ele só é escondido, porque o histórico deles o referencia.
    pub fn delete_repository(&self, id: &str) -> Result<()> {
        let conn = self.lock();
        fetch(&conn, id)?;
        let (total, active): (u32, u32) = conn.query_row(
            "SELECT COUNT(*), COUNT(*) FILTER (WHERE state <> 'archived') \
             FROM workspaces WHERE repository_id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if active > 0 {
            return Err(StoreError::Constraint(format!(
                "the repository still has {active} workspace(s); archive them first"
            )));
        }
        if total == 0 {
            conn.execute("DELETE FROM repositories WHERE id = ?1", [id])?;
        } else {
            conn.execute(
                "UPDATE repositories SET removed_at = ?2 WHERE id = ?1",
                params![id, now_ms()],
            )?;
        }
        Ok(())
    }

    /// Traz de volta um repositório removido que tinha este caminho, se houver.
    pub fn restore_repository(&self, path: &str) -> Result<Option<Repository>> {
        Ok(self
            .lock()
            .query_row(
                &format!(
                    "UPDATE repositories SET removed_at = NULL \
                     WHERE path = ?1 AND removed_at IS NOT NULL RETURNING {COLS}"
                ),
                [path],
                from_row,
            )
            .optional()?)
    }
}
