// SPDX-License-Identifier: AGPL-3.0-or-later

//! Gerenciador de worktrees do Aidle.
//!
//! Usa o `git` do sistema por CLI (mais compatível com worktrees que libgit2). Operações que
//! mexem no `.git` compartilhado são serializadas por repositório. Nada aqui conhece o banco:
//! quem orquestra os passos (worktree → copy files → setup) é o daemon.

mod changes;
mod copy;
mod error;
mod git;
mod names;
mod publish;
mod script;

pub use changes::{ChangeStatus, FileChange, FileDiff, is_safe_relative};
pub use copy::{CopyReport, copy_files};
pub use error::{GitError, Result};
pub use git::{CreateWorktree, Git, RepoInfo};
pub use names::{validate_branch_name, validate_workspace_name};
pub use script::{ScriptEnv, ScriptResult, ScriptSpec, run_script};
