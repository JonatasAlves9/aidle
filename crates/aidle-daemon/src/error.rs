use aidle_agent::AgentError;
use aidle_git::GitError;
use aidle_store::StoreError;
use thiserror::Error;

pub type Result<T> = std::result::Result<T, CoreError>;

/// Erro das operações do núcleo. A API traduz cada variante num status HTTP.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("não encontrado: {0}")]
    NotFound(String),
    /// A operação não é válida no estado atual (workspace ainda criando, nome repetido...).
    #[error("conflito: {0}")]
    Conflict(String),
    #[error("pedido inválido: {0}")]
    Invalid(String),
    #[error("{0}")]
    Git(GitError),
    #[error("{0}")]
    Agent(AgentError),
    #[error("erro interno: {0}")]
    Internal(String),
}

impl From<StoreError> for CoreError {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::NotFound { .. } => Self::NotFound(e.to_string()),
            StoreError::Conflict(_) => Self::Conflict(e.to_string()),
            StoreError::Constraint(_) => Self::Conflict(e.to_string()),
            other => Self::Internal(other.to_string()),
        }
    }
}

impl From<GitError> for CoreError {
    fn from(e: GitError) -> Self {
        match e {
            GitError::InvalidName(_) | GitError::InvalidPath(_) | GitError::NotARepository(_) => {
                Self::Invalid(e.to_string())
            }
            other => Self::Git(other),
        }
    }
}

impl From<AgentError> for CoreError {
    fn from(e: AgentError) -> Self {
        match e {
            AgentError::InvalidArgument(_) => Self::Invalid(e.to_string()),
            AgentError::UnknownPermissionRequest(_) => Self::NotFound(e.to_string()),
            other => Self::Agent(other),
        }
    }
}
