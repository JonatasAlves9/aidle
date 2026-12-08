// SPDX-License-Identifier: AGPL-3.0-or-later

//! Pull requests, atrás da interface [`GitHost`] (ADR 0006). Hoje a implementação é o `gh`
//! ([`GhCli`]), que já cuida do login: o Aidle não guarda token nenhum. `git push` não passa
//! por aqui, é o `git` do sistema.

mod gh;
pub mod testing;

use std::path::Path;

use async_trait::async_trait;
use thiserror::Error;

pub use gh::GhCli;

#[derive(Debug, Error)]
pub enum HostError {
    #[error("the GitHub CLI (gh) is not installed")]
    NotInstalled,
    /// O `gh` terminou com erro; a mensagem é a dele.
    #[error("{0}")]
    Command(String),
    #[error("unexpected answer from gh: {0}")]
    Parse(String),
}

pub type Result<T> = std::result::Result<T, HostError>;

/// Se dá para falar com o servidor, e como quem.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostStatus {
    pub installed: bool,
    pub account: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrState {
    Open,
    Merged,
    Closed,
}

impl PrState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Merged => "merged",
            Self::Closed => "closed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Pending,
    Success,
    Failure,
    Skipped,
}

impl CheckState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Success => "success",
            Self::Failure => "failure",
            Self::Skipped => "skipped",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub state: CheckState,
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub oid: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    pub number: u64,
    pub url: String,
    pub title: String,
    pub body: String,
    pub state: PrState,
    pub draft: bool,
    /// `approved`, `changes_requested`, `review_required` ou nada.
    pub review: Option<String>,
    pub conflicts: bool,
    /// `mergeStateStatus` do GitHub em minúsculas (`clean`, `blocked`, `behind`...).
    pub merge_state: String,
    pub checks: Vec<Check>,
    pub reviewers: Vec<String>,
    pub commits: Vec<Commit>,
    /// Último commit do PR: o merge só acontece se ele ainda for este.
    pub head_oid: String,
}

#[derive(Debug, Clone, Copy)]
pub struct NewPullRequest<'a> {
    pub head: &'a str,
    pub base: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub draft: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeMethod {
    Squash,
    Merge,
    Rebase,
}

/// As operações rodam dentro de um worktree, de onde saem o repositório e o remoto.
#[async_trait]
pub trait GitHost: Send + Sync {
    async fn status(&self) -> HostStatus;

    /// O PR aberto cuja origem é `branch`, se houver.
    async fn find_open(&self, dir: &Path, branch: &str) -> Result<Option<PullRequest>>;

    async fn view(&self, dir: &Path, number: u64) -> Result<PullRequest>;

    /// Só o estado do PR: a consulta mais barata, para conferências em segundo plano.
    async fn state(&self, dir: &Path, number: u64) -> Result<PrState>;

    /// Abre o PR (a branch já precisa estar no remoto) e devolve a URL.
    async fn create(&self, dir: &Path, pr: NewPullRequest<'_>) -> Result<String>;

    /// Faz o merge. Não apaga a branch.
    async fn merge(
        &self,
        dir: &Path,
        number: u64,
        method: MergeMethod,
        head_oid: &str,
    ) -> Result<()>;
}
