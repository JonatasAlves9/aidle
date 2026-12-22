// SPDX-License-Identifier: AGPL-3.0-or-later

//! Conferência em segundo plano dos PRs abertos, para um merge feito no GitHub levar o
//! workspace a `done` sem ninguém abrir a tela dele.
//!
//! Econômica com o `gh`: só entram workspaces prontos com PR ligado e ainda `open`; sem nenhum,
//! a rodada não chama o `gh`. Com algum, é um `gh auth status` e um `gh pr view --json state`
//! por PR, um de cada vez e espaçados. Quando nada dá certo (sem login, sem rede), a espera
//! dobra até 8x o intervalo, e o log só fala quando o problema muda.

use std::time::Duration;

use aidle_store::{PullRequestLink, Workspace, WorkspaceFilter, WorkspaceState};
use tokio::task::JoinHandle;

use crate::core::Core;
use crate::error::{CoreError, Result};

/// Espera antes da primeira rodada: o que foi mergeado com o daemon desligado aparece logo,
/// sem competir com a subida.
const FIRST_ROUND_DELAY: Duration = Duration::from_secs(15);

/// Teto do backoff, em múltiplos do intervalo.
const MAX_BACKOFF: u32 = 8;

/// O resultado de uma rodada.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrCheckReport {
    /// PRs consultados com sucesso.
    pub checked: usize,
    /// Quantos deles mudaram de estado (e foram gravados).
    pub changed: usize,
    /// PRs que não deu para consultar.
    pub failed: usize,
    /// O que impediu a rodada ou o primeiro erro dela, para o log.
    pub problem: Option<String>,
}

fn is_open(ws: &Workspace) -> bool {
    ws.state == WorkspaceState::Ready && ws.pull_request.as_ref().is_some_and(|p| p.state == "open")
}

impl Core {
    /// Uma rodada: consulta o estado de cada PR aberto e grava o que mudou. A falha num
    /// workspace não interrompe os outros.
    pub async fn check_open_pull_requests(&self) -> Result<PrCheckReport> {
        let candidates: Vec<Workspace> = self
            .db(|s| s.list_workspaces(&WorkspaceFilter::default()))
            .await?
            .into_iter()
            .filter(is_open)
            .collect();
        let mut report = PrCheckReport::default();
        if candidates.is_empty() {
            return Ok(report);
        }
        let status = self.host.status().await;
        if !status.installed || status.account.is_none() {
            report.problem = Some(if status.installed {
                "not signed in to GitHub (gh auth login)".into()
            } else {
                "the GitHub CLI (gh) is not installed".into()
            });
            return Ok(report);
        }
        for (i, ws) in candidates.iter().enumerate() {
            if i > 0 {
                tokio::time::sleep(self.config.pr_check_spacing).await;
            }
            match self.check_pull_request(&ws.id).await {
                Ok(None) => {}
                Ok(Some(changed)) => {
                    report.checked += 1;
                    report.changed += usize::from(changed);
                }
                Err(e) => {
                    tracing::debug!(workspace = %ws.id, "não consegui conferir o PR: {e}");
                    report.failed += 1;
                    if report.problem.is_none() {
                        report.problem = Some(format!("{}: {e}", ws.name));
                    }
                }
            }
        }
        Ok(report)
    }

    /// `None` quando o workspace deixou de ser candidato durante a rodada (arquivado, ou a UI
    /// já gravou outro estado).
    async fn check_pull_request(&self, id: &str) -> Result<Option<bool>> {
        let ws = self.get_workspace(id).await?;
        if !is_open(&ws) {
            return Ok(None);
        }
        let (ws, path) = self.workspace_tree(id).await?;
        let Some(link) = ws.pull_request.clone() else {
            return Ok(None);
        };
        let number = u64::try_from(link.number)
            .map_err(|_| CoreError::Internal(format!("invalid PR number {}", link.number)))?;
        let state = self.host.state(&path, number).await?;
        let link = PullRequestLink {
            state: state.as_str().into(),
            ..link
        };
        self.record_link(&ws, link, state).await.map(Some)
    }

    /// Começa a conferência periódica, se `Config::pr_check_interval` estiver ligado. A tarefa
    /// vive até o processo sair.
    pub fn spawn_pull_request_checks(&self) -> Option<JoinHandle<()>> {
        let interval = self.config.pr_check_interval?;
        let core = self.clone();
        Some(tokio::spawn(async move { core.check_loop(interval).await }))
    }

    async fn check_loop(self, interval: Duration) {
        let mut wait = FIRST_ROUND_DELAY.min(interval);
        let mut last_problem: Option<String> = None;
        loop {
            tokio::time::sleep(wait).await;
            // Cada rodada numa tarefa própria: nem um panic derruba o laço.
            let core = self.clone();
            let report =
                match tokio::spawn(async move { core.check_open_pull_requests().await }).await {
                    Ok(Ok(report)) => report,
                    Ok(Err(e)) => PrCheckReport {
                        problem: Some(e.to_string()),
                        ..Default::default()
                    },
                    Err(e) => PrCheckReport {
                        problem: Some(format!("the check crashed: {e}")),
                        ..Default::default()
                    },
                };
            // Recua só se nada deu certo: um PR quebrado não atrasa os outros.
            wait = if report.problem.is_some() && report.checked == 0 {
                (wait.max(interval) * 2).min(interval * MAX_BACKOFF)
            } else {
                interval
            };
            if report.changed > 0 {
                tracing::info!("{} PR(s) mudaram de estado no GitHub", report.changed);
            }
            match (&report.problem, &last_problem) {
                (Some(p), last) if last.as_ref() != Some(p) => tracing::warn!(
                    "conferência de PRs: {p}; próxima em {} min",
                    wait.as_secs().div_ceil(60)
                ),
                (None, Some(_)) => tracing::info!("conferência de PRs voltou a funcionar"),
                _ => {}
            }
            last_problem = report.problem;
        }
    }
}
