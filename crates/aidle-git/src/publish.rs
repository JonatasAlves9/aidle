//! O que é preciso para publicar o trabalho de um worktree: commit e push. Nunca `--force`.

use std::path::Path;
use std::time::Duration;

use crate::error::{GitError, Result};
use crate::git::{Git, git};
use crate::names::validate_branch_name;

const PUSH_TIMEOUT: Duration = Duration::from_secs(180);

/// `.context/` é do Aidle e do agente, nunca vai num commit.
const NOT_ARTIFACTS: &str = ":(exclude).context";

impl Git {
    pub async fn has_remote(&self, worktree: &Path) -> bool {
        git(worktree, &["remote", "get-url", "origin"])
            .await
            .is_ok()
    }

    /// A branch do worktree; `None` com o `HEAD` solto.
    pub async fn current_branch(&self, worktree: &Path) -> Option<String> {
        git(worktree, &["symbolic-ref", "--quiet", "--short", "HEAD"])
            .await
            .ok()
    }

    /// Há algo para commitar, sem contar `.context/`.
    pub async fn has_uncommitted(&self, worktree: &Path) -> Result<bool> {
        let args = ["status", "--porcelain", "--", ".", NOT_ARTIFACTS];
        Ok(!git(worktree, &args).await?.is_empty())
    }

    /// Commits de `HEAD` que `from` não tem. `None` se `from` não existe.
    pub async fn commits_since(&self, worktree: &Path, from: &str) -> Option<u32> {
        if from.starts_with('-') {
            return None;
        }
        let range = format!("{from}..HEAD");
        git(worktree, &["rev-list", "--count", &range, "--"])
            .await
            .ok()?
            .parse()
            .ok()
    }

    /// Commita tudo menos `.context/`. `false` se não havia nada.
    pub async fn commit_all(&self, worktree: &Path, message: &str) -> Result<bool> {
        git(worktree, &["add", "--all"]).await?;
        git(worktree, &["reset", "--quiet", "--", ".context"]).await?;
        let staged = git(worktree, &["diff", "--cached", "--name-only"]).await?;
        if staged.is_empty() {
            return Ok(false);
        }
        // `--message=` para um texto começando com `-` não virar opção.
        let message = format!("--message={message}");
        git(worktree, &["commit", &message]).await?;
        Ok(true)
    }

    /// `git push --set-upstream origin <branch>`, com as credenciais do usuário.
    pub async fn push(&self, worktree: &Path, branch: &str) -> Result<()> {
        validate_branch_name(branch)?;
        let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
        let args = ["push", "--set-upstream", "origin", &refspec];
        tokio::time::timeout(PUSH_TIMEOUT, git(worktree, &args))
            .await
            .map_err(|_| GitError::Command {
                args: args.join(" "),
                status: "timeout".into(),
                stderr: "git push took too long".into(),
            })??;
        Ok(())
    }
}
