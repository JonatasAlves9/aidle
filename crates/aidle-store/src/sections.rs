// SPDX-License-Identifier: AGPL-3.0-or-later
use rusqlite::params;

use crate::{Result, Section, Store, StoreError, new_id};

fn not_found(id: &str) -> StoreError {
    StoreError::NotFound {
        entity: "section",
        id: id.into(),
    }
}

impl Store {
    pub fn list_sections(&self) -> Result<Vec<Section>> {
        let conn = self.lock();
        let mut stmt = conn.prepare("SELECT id, name FROM sections ORDER BY id")?;
        Ok(stmt
            .query_map([], |r| {
                Ok(Section {
                    id: r.get(0)?,
                    name: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Falha com `Constraint` se já houver uma com o mesmo nome.
    pub fn create_section(&self, name: &str) -> Result<Section> {
        let id = new_id();
        self.lock().execute(
            "INSERT INTO sections (id, name) VALUES (?1, ?2)",
            params![id, name],
        )?;
        Ok(Section {
            id,
            name: name.into(),
        })
    }

    pub fn rename_section(&self, id: &str, name: &str) -> Result<()> {
        let n = self.lock().execute(
            "UPDATE sections SET name = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        if n == 0 {
            return Err(not_found(id));
        }
        Ok(())
    }

    /// Os workspaces da seção ficam sem seção.
    pub fn delete_section(&self, id: &str) -> Result<()> {
        let n = self
            .lock()
            .execute("DELETE FROM sections WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(not_found(id));
        }
        Ok(())
    }
}
