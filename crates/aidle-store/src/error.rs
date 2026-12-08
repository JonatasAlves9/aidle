// SPDX-License-Identifier: AGPL-3.0-or-later
use thiserror::Error;

pub type Result<T> = std::result::Result<T, StoreError>;

#[derive(Debug, Error)]
pub enum StoreError {
    /// A entidade não existe.
    #[error("{entity} not found: {id}")]
    NotFound { entity: &'static str, id: String },
    /// Violação de unicidade (caminho de repositório, nome de workspace etc.).
    #[error("already exists: {0}")]
    Conflict(String),
    /// Violação de chave estrangeira ou de `CHECK` (dado inválido ou entidade ainda em uso).
    #[error("invalid or in-use data: {0}")]
    Constraint(String),
    /// O banco foi criado por uma versão mais nova do Aidle.
    #[error("database has schema v{found}, but this version only knows up to v{supported}")]
    SchemaTooNew { found: u32, supported: u32 },
    #[error("SQLite error: {0}")]
    Sqlite(rusqlite::Error),
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode::ConstraintViolation;
        if let rusqlite::Error::SqliteFailure(f, msg) = &e
            && f.code == ConstraintViolation
        {
            let msg = msg.clone().unwrap_or_else(|| f.to_string());
            return if msg.starts_with("UNIQUE") {
                Self::Conflict(msg)
            } else {
                Self::Constraint(msg)
            };
        }
        Self::Sqlite(e)
    }
}
