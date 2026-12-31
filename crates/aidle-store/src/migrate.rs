// SPDX-License-Identifier: AGPL-3.0-or-later

//! Migrações versionadas e só para frente. A versão aplicada fica em `PRAGMA user_version`.

use rusqlite::Connection;

use crate::error::{Result, StoreError};

/// Cada item é uma migração, na ordem. Nunca edite uma já publicada: acrescente outra.
const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_init", include_str!("../migrations/0001_init.sql")),
    (
        "0002_delete_sessions",
        include_str!("../migrations/0002_delete_sessions.sql"),
    ),
    (
        "0003_session_effort",
        include_str!("../migrations/0003_session_effort.sql"),
    ),
    (
        "0004_pull_requests",
        include_str!("../migrations/0004_pull_requests.sql"),
    ),
    (
        "0005_history",
        include_str!("../migrations/0005_history.sql"),
    ),
    (
        "0006_routines",
        include_str!("../migrations/0006_routines.sql"),
    ),
    (
        "0007_removed_repositories",
        include_str!("../migrations/0007_removed_repositories.sql"),
    ),
    (
        "0008_auto_mode",
        include_str!("../migrations/0008_auto_mode.sql"),
    ),
    (
        "0009_trusted_configs",
        include_str!("../migrations/0009_trusted_configs.sql"),
    ),
    (
        "0010_sections",
        include_str!("../migrations/0010_sections.sql"),
    ),
    (
        "0011_workspace_title",
        include_str!("../migrations/0011_workspace_title.sql"),
    ),
    (
        "0012_message_search",
        include_str!("../migrations/0012_message_search.sql"),
    ),
    (
        "0013_repository_memory",
        include_str!("../migrations/0013_repository_memory.sql"),
    ),
    (
        "0014_named_scripts",
        include_str!("../migrations/0014_named_scripts.sql"),
    ),
    (
        "0015_conductor",
        include_str!("../migrations/0015_conductor.sql"),
    ),
    (
        "0016_search_skips_task_updates",
        include_str!("../migrations/0016_search_skips_task_updates.sql"),
    ),
    (
        "0017_search_skips_system_messages",
        include_str!("../migrations/0017_search_skips_system_messages.sql"),
    ),
];

pub const LATEST_VERSION: u32 = MIGRATIONS.len() as u32;

pub fn current_version(conn: &Connection) -> Result<u32> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

/// Aplica as migrações pendentes, cada uma em sua própria transação.
pub fn run(conn: &mut Connection) -> Result<()> {
    let found = current_version(conn)?;
    if found > LATEST_VERSION {
        return Err(StoreError::SchemaTooNew {
            found,
            supported: LATEST_VERSION,
        });
    }
    for (i, (_name, sql)) in MIGRATIONS.iter().enumerate().skip(found as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        // `user_version` não aceita parâmetros; o valor vem de um índice nosso.
        tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
        tx.commit()?;
    }
    Ok(())
}
