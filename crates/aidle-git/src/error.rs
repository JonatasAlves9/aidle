use std::path::PathBuf;

use thiserror::Error;

pub type Result<T> = std::result::Result<T, GitError>;

#[derive(Debug, Error)]
pub enum GitError {
    #[error("não é um repositório git: {}", .0.display())]
    NotARepository(PathBuf),
    /// O `git` terminou com erro. `stderr` vai para `failure_reason` do workspace.
    #[error("`git {args}` falhou ({status}): {stderr}")]
    Command {
        args: String,
        status: String,
        stderr: String,
    },
    #[error("nome inválido: {0}")]
    InvalidName(String),
    #[error("caminho inválido: {0}")]
    InvalidPath(String),
    #[error("falha de E/S: {0}")]
    Io(#[from] std::io::Error),
}
