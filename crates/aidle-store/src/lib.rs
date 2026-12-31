// SPDX-License-Identifier: AGPL-3.0-or-later

//! Armazenamento do Aidle em SQLite.
//!
//! A API é **síncrona**: cada chamada pega um mutex e roda uma consulta curta. Quem estiver
//! em contexto async (o daemon) deve chamar por `tokio::task::spawn_blocking`.
//! O modo WAL deixa leituras e escritas concorrerem; o mutex serializa só dentro do processo.

mod error;
mod events;
mod history;
mod migrate;
mod model;
mod repositories;
mod routines;
mod search;
mod sections;
mod sessions;
mod workspaces;

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

pub use error::{Result, StoreError};
pub use migrate::LATEST_VERSION;
pub use model::*;
pub use search::{MATCH_END, MATCH_START, MemoryNote, SearchHit, match_query, recall_query};

#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}

impl Store {
    /// Abre (ou cria) o banco em `path` e aplica as migrações pendentes.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    /// Banco em memória, para testes.
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        // `journal_mode` devolve uma linha; em memória o SQLite mantém `memory`.
        conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL;")?;
        migrate::run(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Versão do schema aplicada (igual a [`LATEST_VERSION`] depois de abrir).
    pub fn schema_version(&self) -> Result<u32> {
        migrate::current_version(&self.lock())
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        // Um pânico em outra thread não corrompe o SQLite; seguimos em frente.
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// UUID v7: ordenável por tempo (docs/domain-model.md).
pub(crate) fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// Epoch em milissegundos, UTC.
pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Converte o texto de uma coluna num enum, como erro de leitura do SQLite.
pub(crate) fn parse_col<T: std::str::FromStr<Err = String>>(
    idx: usize,
    text: &str,
) -> rusqlite::Result<T> {
    text.parse().map_err(|e: String| {
        rusqlite::Error::FromSqlConversionFailure(
            idx,
            rusqlite::types::Type::Text,
            Box::<dyn std::error::Error + Send + Sync>::from(e),
        )
    })
}
