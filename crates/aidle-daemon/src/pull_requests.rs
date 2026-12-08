// SPDX-License-Identifier: AGPL-3.0-or-later

//! Pull requests de um workspace: commit, push e o que o `GitHost` sabe do PR.
//!
//! O status do quadro acompanha o PR só quando o estado dele **muda**: um PR que aparece move
//! o workspace para `review`, e um merge move para `done`. Fora isso, quem manda é o usuário.
//! As mudanças chegam quando a UI consulta o PR ou pela conferência em segundo plano
//! (`pr_watcher.rs`).

use std::path::{Path, PathBuf};

use aidle_host::{MergeMethod, NewPullRequest, PrState, PullRequest};
use aidle_store::{PullRequestLink, SessionState, Workspace, WorkspaceStatus};
use serde::Serialize;
use ts_rs::TS;

use crate::core::Core;
use crate::error::{CoreError, Result};

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CheckDto {
    pub name: String,
    #[ts(type = "\"pending\" | \"success\" | \"failure\" | \"skipped\"")]
    pub state: &'static str,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CommitDto {
    pub oid: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PullRequestDto {
    pub number: u64,
    pub url: String,
    pub title: String,
    pub body: String,
    #[ts(type = "\"open\" | \"merged\" | \"closed\"")]
    pub state: &'static str,
    pub draft: bool,
    /// `approved`, `changes_requested`, `review_required` ou `null`.
    pub review: Option<String>,
    pub conflicts: bool,
    /// `mergeStateStatus` do GitHub em minúsculas.
    pub merge_state: String,
    pub checks: Vec<CheckDto>,
    pub reviewers: Vec<String>,
    pub commits: Vec<CommitDto>,
    pub head_oid: String,
}

impl From<PullRequest> for PullRequestDto {
    fn from(p: PullRequest) -> Self {
        Self {
            number: p.number,
            url: p.url,
            title: p.title,
            body: p.body,
            state: p.state.as_str(),
            draft: p.draft,
            review: p.review,
            conflicts: p.conflicts,
            merge_state: p.merge_state,
            checks: p
                .checks
                .into_iter()
                .map(|c| CheckDto {
                    name: c.name,
                    state: c.state.as_str(),
                    url: c.url,
                })
                .collect(),
            reviewers: p.reviewers,
            commits: p
                .commits
                .into_iter()
                .map(|c| CommitDto {
                    oid: c.oid,
                    title: c.title,
                })
                .collect(),
            head_oid: p.head_oid,
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PullRequestStatusDto {
    /// Por que não dá para usar PRs aqui (sem remoto, sem `gh`, sem login, erro do GitHub).
    pub unavailable: Option<String>,
    pub pr: Option<PullRequestDto>,
    /// Há alterações não commitadas (sem contar `.context/`).
    pub uncommitted: bool,
    /// Commits que a base não tem.
    pub ahead: u32,
    /// Commits que ainda não foram para o `origin`.
    pub unpushed: u32,
}

pub struct NewPullRequestRequest {
    pub title: String,
    pub body: String,
    pub draft: bool,
}

pub struct ContinueOutcome {
    pub workspace: Workspace,
    pub previous_branch: String,
    /// Algo ficou na branch antiga e merece atenção.
    pub warning: Option<String>,
}

/// `x` → `x-v1`, `x-v1` → `x-v2`.
fn next_branch(branch: &str) -> String {
    if let Some((stem, n)) = branch.rsplit_once("-v")
        && let Ok(n) = n.parse::<u32>()
    {
        return format!("{stem}-v{}", n.saturating_add(1));
    }
    format!("{branch}-v1")
}

/// A base como o GitHub a conhece: sem o prefixo do remoto.
fn remote_name(base: &str) -> &str {
    base.strip_prefix("origin/").unwrap_or(base)
}

impl Core {
    pub async fn pull_request_status(&self, id: &str) -> Result<PullRequestStatusDto> {
        let (ws, path) = self.workspace_tree(id).await?;
        let uncommitted = self.git.has_uncommitted(&path).await?;
        let ahead = self
            .git
            .commits_since(&path, &ws.base_branch)
            .await
            .unwrap_or(0);
        let upstream = format!("origin/{}", ws.branch);
        let unpushed = self
            .git
            .commits_since(&path, &upstream)
            .await
            .unwrap_or(ahead);
        let (pr, unavailable) = match self.find_pull_request(&ws, &path).await {
            Ok(pr) => (pr, None),
            Err(CoreError::Host(reason) | CoreError::Conflict(reason)) => (None, Some(reason)),
            Err(other) => return Err(other),
        };
        Ok(PullRequestStatusDto {
            unavailable,
            pr: pr.map(Into::into),
            uncommitted,
            ahead,
            unpushed,
        })
    }

    async fn require_github(&self, path: &Path) -> Result<()> {
        if !self.git.has_remote(path).await {
            return Err(CoreError::Conflict(
                "this repository has no `origin` remote".into(),
            ));
        }
        let status = self.host.status().await;
        if !status.installed {
            return Err(CoreError::Conflict(
                "install the GitHub CLI (gh) to open pull requests".into(),
            ));
        }
        if status.account.is_none() {
            return Err(CoreError::Conflict(
                "not signed in to GitHub: run `gh auth login` in a terminal".into(),
            ));
        }
        Ok(())
    }

    /// O PR aberto da branch (inclusive um criado pelo agente) ou o último que ligamos.
    async fn find_pull_request(&self, ws: &Workspace, path: &Path) -> Result<Option<PullRequest>> {
        self.require_github(path).await?;
        let found = match self.host.find_open(path, &ws.branch).await? {
            Some(pr) => Some(pr),
            None => match &ws.pull_request {
                Some(link) => {
                    let number = u64::try_from(link.number).unwrap_or_default();
                    Some(self.host.view(path, number).await?)
                }
                None => None,
            },
        };
        if let Some(pr) = &found {
            self.record_pull_request(ws, pr).await?;
        }
        Ok(found)
    }

    async fn record_pull_request(&self, ws: &Workspace, pr: &PullRequest) -> Result<()> {
        let link = PullRequestLink {
            number: i64::try_from(pr.number).unwrap_or_default(),
            url: pr.url.clone(),
            state: pr.state.as_str().into(),
        };
        self.record_link(ws, link, pr.state).await.map(drop)
    }

    /// Grava o estado do PR e move o status se ele mudou. Devolve se algo mudou.
    pub(crate) async fn record_link(
        &self,
        ws: &Workspace,
        link: PullRequestLink,
        state: PrState,
    ) -> Result<bool> {
        if ws.pull_request.as_ref() == Some(&link) {
            return Ok(false);
        }
        let status = match state {
            PrState::Merged => Some(WorkspaceStatus::Done),
            PrState::Open
                if matches!(
                    ws.status,
                    WorkspaceStatus::Backlog | WorkspaceStatus::InProgress
                ) =>
            {
                Some(WorkspaceStatus::Review)
            }
            _ => None,
        };
        let id = ws.id.clone();
        let updated = self.db(move |s| s.link_pull_request(&id, &link)).await?;
        match status {
            Some(status) => {
                self.set_workspace_status(&updated.id, status).await?;
            }
            None => self
                .bus
                .publish(crate::bus::ServerEvent::WorkspaceUpdated(updated)),
        }
        Ok(true)
    }

    /// O worktree em repouso: na branch do workspace e sem o agente no meio de um turno
    /// (commitar ou trocar de branch agora pegaria arquivos pela metade).
    async fn quiet_tree(&self, id: &str) -> Result<(Workspace, PathBuf)> {
        let (ws, path) = self.workspace_tree(id).await?;
        let busy = self.list_sessions(id).await?.iter().any(|s| {
            matches!(
                s.state,
                SessionState::Running | SessionState::WaitingForUser
            )
        });
        if busy {
            return Err(CoreError::Conflict(
                "wait for the agent to finish first".into(),
            ));
        }
        match self.git.current_branch(&path).await {
            Some(branch) if branch == ws.branch => {}
            other => {
                return Err(CoreError::Conflict(format!(
                    "the worktree is on {}, not on {}; switch back first",
                    other.as_deref().unwrap_or("a detached commit"),
                    ws.branch
                )));
            }
        }
        Ok((ws, path))
    }

    /// [`Self::quiet_tree`] com o GitHub ao alcance.
    async fn publishable(&self, id: &str) -> Result<(Workspace, PathBuf)> {
        let (ws, path) = self.quiet_tree(id).await?;
        self.require_github(&path).await?;
        Ok((ws, path))
    }

    /// Depois do merge, segue no mesmo worktree numa branch nova a partir da base atualizada.
    /// A branch antiga fica. Recusa com alterações não commitadas.
    pub async fn continue_workspace(&self, id: &str) -> Result<ContinueOutcome> {
        let (ws, path) = self.quiet_tree(id).await?;
        let Some(link) = ws.pull_request.as_ref().filter(|l| l.state == "merged") else {
            return Err(CoreError::Conflict(
                "continue is for a workspace whose pull request is merged".into(),
            ));
        };
        if self.git.has_uncommitted(&path).await? {
            return Err(CoreError::Conflict(
                "commit or discard the uncommitted changes first".into(),
            ));
        }

        // A base local pode estar atrasada: com ela, o diff mostraria de novo o que já entrou.
        let base = if self.git.has_remote(&path).await {
            let name = remote_name(&ws.base_branch);
            self.git.fetch(&path, name).await?;
            format!("origin/{name}")
        } else {
            ws.base_branch.clone()
        };
        let mut branch = next_branch(&ws.branch);
        while self.git.branch_exists(&path, &branch).await?
            || self
                .git
                .ref_exists(&path, &format!("origin/{branch}"))
                .await?
        {
            branch = next_branch(&branch);
        }

        // Só um aviso: sem conseguir perguntar ao GitHub, segue sem ele.
        let number = u64::try_from(link.number).unwrap_or_default();
        let left_behind = match self.host.view(&path, number).await {
            Ok(pr) => !self.git.head_is_in(&path, &pr.head_oid).await,
            Err(_) => false,
        };
        let warning = left_behind.then(|| {
            format!(
                "Some commits on {} are not in the merged pull request. They stay on that branch.",
                ws.branch
            )
        });

        self.git.switch_new(&path, &branch, &base).await?;
        let (wid, new_branch) = (ws.id.clone(), branch.clone());
        let updated = self
            .db(move |s| s.continue_workspace(&wid, &new_branch, &base))
            .await?;
        self.bus
            .publish(crate::bus::ServerEvent::WorkspaceUpdated(updated.clone()));
        Ok(ContinueOutcome {
            workspace: updated,
            previous_branch: ws.branch,
            warning,
        })
    }

    /// Commita o que estiver pendente, envia a branch e abre o PR.
    pub async fn create_pull_request(
        &self,
        id: &str,
        req: NewPullRequestRequest,
    ) -> Result<PullRequestStatusDto> {
        let title = req.title.trim();
        if title.is_empty() {
            return Err(CoreError::Invalid("the title cannot be empty".into()));
        }
        let (ws, path) = self.publishable(id).await?;
        if self.host.find_open(&path, &ws.branch).await?.is_some() {
            return Err(CoreError::Conflict(
                "this branch already has an open pull request".into(),
            ));
        }
        self.git.commit_all(&path, title).await?;
        if self.git.commits_since(&path, &ws.base_branch).await == Some(0) {
            return Err(CoreError::Conflict(
                "there is nothing to open a pull request with yet".into(),
            ));
        }
        self.git.push(&path, &ws.branch).await?;
        self.host
            .create(
                &path,
                NewPullRequest {
                    head: &ws.branch,
                    base: remote_name(&ws.base_branch),
                    title,
                    body: &req.body,
                    draft: req.draft,
                },
            )
            .await?;
        self.pull_request_status(id).await
    }

    /// Commita o que estiver pendente e envia para o PR aberto.
    pub async fn push_pull_request(&self, id: &str, message: &str) -> Result<PullRequestStatusDto> {
        let (ws, path) = self.publishable(id).await?;
        let message = message.trim();
        if self.git.has_uncommitted(&path).await? {
            if message.is_empty() {
                return Err(CoreError::Invalid("the message cannot be empty".into()));
            }
            self.git.commit_all(&path, message).await?;
        }
        self.git.push(&path, &ws.branch).await?;
        self.pull_request_status(id).await
    }

    /// Merge no GitHub. A branch não é apagada.
    pub async fn merge_pull_request(
        &self,
        id: &str,
        method: MergeMethod,
        head_oid: &str,
    ) -> Result<PullRequestStatusDto> {
        let (ws, path) = self.workspace_tree(id).await?;
        self.require_github(&path).await?;
        let Some(link) = &ws.pull_request else {
            return Err(CoreError::Conflict(
                "this workspace has no pull request".into(),
            ));
        };
        let number = u64::try_from(link.number).unwrap_or_default();
        self.host.merge(&path, number, method, head_oid).await?;
        self.pull_request_status(id).await
    }
}

#[cfg(test)]
mod tests {
    use super::next_branch;

    #[test]
    fn nome_da_branch_seguinte() {
        assert_eq!(next_branch("aidle/lisbon"), "aidle/lisbon-v1");
        assert_eq!(next_branch("aidle/lisbon-v1"), "aidle/lisbon-v2");
        assert_eq!(next_branch("aidle/dev-vm"), "aidle/dev-vm-v1");
    }
}
