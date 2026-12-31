// SPDX-License-Identifier: AGPL-3.0-or-later

//! Repositórios e workspaces: registrar, criar (worktree → copy files → setup), retomar um setup
//! que falhou e arquivar.

use std::path::{Path, PathBuf};

use aidle_git::{
    CopyReport, CreateWorktree, ScriptEnv, ScriptSpec, copy_files, run_script,
    validate_workspace_name,
};
use aidle_store::{
    NewRepository, NewWorkspace, Repository, RepositoryPatch, Workspace, WorkspaceFilter,
    WorkspaceHistory, WorkspaceKind, WorkspaceState, WorkspaceStatus, clean_named_scripts,
};

use crate::bus::ServerEvent;
use crate::core::Core;
use crate::error::{CoreError, Result};

/// Passos da criação, na ordem. `workspaces.setup_step` conta quantos já terminaram.
pub const SETUP_STEPS: [&str; 3] = ["Create worktree", "Copy files", "Run setup script"];

const PORT_START: i64 = 5100;
const PORT_STEP: i64 = 10;

/// Nome automático: id curto e aleatório, repetido até não colidir com os existentes.
fn generate_name(taken: impl Fn(&str) -> bool) -> String {
    loop {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let name = format!("ws-{}", &id[..6]);
        if !taken(&name) {
            return name;
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct NewWorkspaceRequest {
    pub repository_id: String,
    /// Vazio gera um nome automático.
    pub name: Option<String>,
    /// Vazio usa a branch padrão do repositório.
    pub base_branch: Option<String>,
    /// Vazio usa `<prefixo><nome>`.
    pub branch: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ArchiveOutcome {
    pub workspace: Workspace,
    /// O script de archive falhou ou estourou o tempo; o workspace foi arquivado mesmo assim.
    pub warning: Option<String>,
}

/// Troca o que não serve em nome de pasta por `-`.
fn slug(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let t = t.trim_matches(|c| c == '-' || c == '.').to_string();
    if t.is_empty() { "repo".into() } else { t }
}

const MAX_TITLE: usize = 48;

/// Título curto a partir da primeira mensagem: as primeiras palavras da primeira linha com texto,
/// sem marcação de markdown, cortadas numa fronteira de palavra.
pub(crate) fn title_from_message(text: &str) -> Option<String> {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("```"))?;
    let clean: String = line
        .chars()
        .filter(|c| !matches!(c, '`' | '*' | '_' | '#' | '>' | '[' | ']'))
        .collect();
    let words: Vec<&str> = clean.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    let mut out = String::new();
    for w in &words {
        let extra = if out.is_empty() { 0 } else { 1 };
        if out.chars().count() + extra + w.chars().count() > MAX_TITLE {
            if out.is_empty() {
                out = w.chars().take(MAX_TITLE).collect();
            }
            out.push('…');
            return Some(out);
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    Some(out)
}

fn nonempty(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

impl Core {
    /// Registra um repositório local (qualquer pasta dentro dele serve).
    pub async fn register_repository(&self, path: &Path) -> Result<Repository> {
        let info = self.git.detect_repo(path).await?;
        let root = info.root.to_string_lossy().into_owned();
        let new = NewRepository {
            name: info.name,
            path: root.clone(),
            remote_url: info.remote_url,
            default_branch: Some(info.default_branch),
            ..Default::default()
        };
        // O UNIQUE do banco também protege, mas a mensagem fica melhor assim.
        if self
            .db(move |s| s.find_repository_by_path(&root))
            .await?
            .is_some()
        {
            return Err(CoreError::Conflict(format!(
                "repository already added: {}",
                new.path
            )));
        }
        let path = new.path.clone();
        if let Some(repo) = self.db(move |s| s.restore_repository(&path)).await? {
            return Ok(repo);
        }
        self.db(move |s| s.create_repository(new)).await
    }

    /// Cria o registro (`creating`) e dispara o provisionamento em segundo plano. O progresso
    /// chega pelo bus (`WorkspaceUpdated`).
    pub async fn create_workspace(&self, req: NewWorkspaceRequest) -> Result<Workspace> {
        self.create_workspace_as(req, WorkspaceKind::Work, None)
            .await
    }

    /// Como [`create_workspace`](Self::create_workspace), com o tipo e a sessão que o pediu.
    pub(crate) async fn create_workspace_as(
        &self,
        req: NewWorkspaceRequest,
        kind: WorkspaceKind,
        parent_session_id: Option<String>,
    ) -> Result<Workspace> {
        let repo_id = req.repository_id.clone();
        let repo = self.db(move |s| s.get_repository(&repo_id)).await?;
        let repo_path = PathBuf::from(&repo.path);
        if kind == WorkspaceKind::Work && self.is_conductor_repository(&repo_path) {
            return Err(CoreError::Invalid(
                "this repository is reserved for the conductor".into(),
            ));
        }

        let existing = {
            let id = repo.id.clone();
            self.db(move |s| {
                s.list_workspaces(&WorkspaceFilter {
                    repository_id: Some(id),
                    include_archived: true,
                })
            })
            .await?
        };

        let title_pending = nonempty(&req.name).is_none();
        let name = match nonempty(&req.name) {
            Some(n) => n.to_string(),
            None => generate_name(|n| existing.iter().any(|w| w.name == n)),
        };
        validate_workspace_name(&name)?;
        if existing.iter().any(|w| w.name == name) {
            return Err(CoreError::Conflict(format!(
                "a workspace named {name:?} already exists"
            )));
        }

        let base = nonempty(&req.base_branch)
            .unwrap_or(&repo.default_branch)
            .to_string();
        if !self.git.ref_exists(&repo_path, &base).await? {
            return Err(CoreError::Invalid(format!(
                "base branch not found: {base:?}"
            )));
        }
        let branch = match nonempty(&req.branch) {
            Some(b) => b.to_string(),
            None => format!("{}{name}", self.config.branch_prefix),
        };
        if self.git.branch_exists(&repo_path, &branch).await? {
            return Err(CoreError::Conflict(format!(
                "branch {branch:?} already exists"
            )));
        }

        let path = self
            .config
            .workspaces_root
            .join(slug(&repo.name))
            .join(&name);
        // Primeira faixa de portas livre entre os workspaces ativos (docs/architecture.md).
        let used: Vec<i64> = existing
            .iter()
            .filter(|w| w.state != WorkspaceState::Archived)
            .filter_map(|w| w.port_base)
            .collect();
        let port_base = (0..)
            .map(|i| PORT_START + i * PORT_STEP)
            .find(|p| !used.contains(p));

        let new = NewWorkspace {
            repository_id: repo.id.clone(),
            name,
            branch,
            base_branch: base,
            path: path.to_string_lossy().into_owned(),
            port_base,
            title_pending,
        };
        let ws = self
            .db(move |s| s.create_workspace_as(new, kind, parent_session_id.as_deref()))
            .await?;
        self.bus.publish(ServerEvent::WorkspaceUpdated(ws.clone()));
        self.spawn_provision(ws.id.clone());
        Ok(ws)
    }

    /// Primeira mensagem de um workspace de nome automático: vira o título dele na sidebar.
    pub(crate) async fn title_workspace_from_message(&self, workspace_id: &str, text: &str) {
        let Some(title) = title_from_message(text) else {
            return;
        };
        let id = workspace_id.to_string();
        match self
            .db(move |s| s.set_workspace_title_if_pending(&id, &title))
            .await
        {
            Ok(Some(ws)) => self.bus.publish(ServerEvent::WorkspaceUpdated(ws)),
            Ok(None) => {}
            Err(e) => tracing::warn!(workspace = %workspace_id, "não deu para titular: {e}"),
        }
    }

    /// Retoma a criação do passo que falhou.
    pub async fn retry_workspace_setup(&self, id: &str) -> Result<Workspace> {
        let ws = self.get_workspace(id).await?;
        if ws.state != WorkspaceState::Failed {
            return Err(CoreError::Conflict(format!(
                "only a failed workspace can be retried (current state: {})",
                ws.state
            )));
        }
        let wid = id.to_string();
        let ws = self.db(move |s| s.mark_workspace_retrying(&wid)).await?;
        self.bus.publish(ServerEvent::WorkspaceUpdated(ws.clone()));
        self.spawn_provision(ws.id.clone());
        Ok(ws)
    }

    /// Os repositórios do usuário. O do conductor é interno e não aparece.
    pub async fn list_repositories(&self) -> Result<Vec<Repository>> {
        let mut repos = self.db(|s| s.list_repositories()).await?;
        repos.retain(|r| !self.is_conductor_repository(Path::new(&r.path)));
        Ok(repos)
    }

    pub async fn get_repository(&self, id: &str) -> Result<Repository> {
        let id = id.to_string();
        self.db(move |s| s.get_repository(&id)).await
    }

    /// Branches locais e remotas, para escolher a base de um workspace.
    pub async fn list_branches(&self, id: &str) -> Result<Vec<String>> {
        let repo = self.get_repository(id).await?;
        Ok(self.git.list_branches(Path::new(&repo.path)).await?)
    }

    pub async fn update_repository(
        &self,
        id: &str,
        mut patch: RepositoryPatch,
    ) -> Result<Repository> {
        if let Some(scripts) = patch.named_scripts.take() {
            patch.named_scripts = Some(clean_named_scripts(scripts).map_err(CoreError::Invalid)?);
        }
        let id = id.to_string();
        self.db(move |s| s.update_repository(&id, patch)).await
    }

    /// Falha com `Conflict` enquanto houver workspaces não arquivados ou rotinas no repositório.
    pub async fn delete_repository(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        let rid = id.clone();
        if self
            .db(move |s| s.count_routines_of_repository(&rid))
            .await?
            > 0
        {
            return Err(CoreError::Conflict(
                "a routine uses this repository; change or delete it first".into(),
            ));
        }
        let filter = WorkspaceFilter {
            repository_id: Some(id.clone()),
            include_archived: false,
        };
        let active = self.list_workspaces(filter).await?;
        if !active.is_empty() {
            let names: Vec<&str> = active.iter().map(|w| w.name.as_str()).collect();
            return Err(CoreError::Conflict(format!(
                "archive these workspaces first: {}",
                names.join(", ")
            )));
        }
        self.db(move |s| s.delete_repository(&id)).await
    }

    pub async fn list_workspaces(&self, filter: WorkspaceFilter) -> Result<Vec<Workspace>> {
        self.db(move |s| s.list_workspaces(&filter)).await
    }

    pub async fn workspace_history(&self) -> Result<Vec<WorkspaceHistory>> {
        self.db(|s| s.workspace_history()).await
    }

    /// Muda a coluna do quadro (`backlog`, `in_progress`, `review`, `done`).
    pub async fn set_workspace_status(
        &self,
        id: &str,
        status: WorkspaceStatus,
    ) -> Result<Workspace> {
        let id = id.to_string();
        let ws = self
            .db(move |s| s.set_workspace_status(&id, status))
            .await?;
        self.bus.publish(ServerEvent::WorkspaceUpdated(ws.clone()));
        Ok(ws)
    }

    pub async fn get_workspace(&self, id: &str) -> Result<Workspace> {
        let id = id.to_string();
        self.db(move |s| s.get_workspace(&id)).await
    }

    fn spawn_provision(&self, id: String) {
        let core = self.clone();
        tokio::spawn(async move {
            if let Err(e) = core.provision(&id).await {
                tracing::error!(workspace = %id, "provisionamento abortado: {e}");
            }
        });
    }

    /// Executa os passos pendentes. Falhas esperadas (git, script) viram `failed` com o motivo.
    async fn provision(&self, id: &str) -> Result<()> {
        let ws = self.get_workspace(id).await?;
        let repo = {
            let rid = ws.repository_id.clone();
            self.db(move |s| s.get_repository(&rid)).await?
        };
        let repo_path = PathBuf::from(&repo.path);
        let ws_path = PathBuf::from(&ws.path);

        for (step, step_name) in SETUP_STEPS
            .iter()
            .enumerate()
            .skip(ws.setup_step.max(0) as usize)
        {
            if let Err(reason) = self.run_step(step, &ws, &repo, &repo_path, &ws_path).await {
                let (wid, name) = (ws.id.clone(), *step_name);
                let failed = self
                    .db(move |s| s.mark_workspace_failed(&wid, name, &reason))
                    .await?;
                self.bus.publish(ServerEvent::WorkspaceUpdated(failed));
                return Ok(());
            }
            if step + 1 < SETUP_STEPS.len() {
                let (wid, done) = (ws.id.clone(), step as i64 + 1);
                let w = self.db(move |s| s.mark_workspace_step(&wid, done)).await?;
                self.bus.publish(ServerEvent::WorkspaceUpdated(w));
            }
        }
        let (wid, total) = (ws.id.clone(), SETUP_STEPS.len() as i64);
        let ready = self
            .db(move |s| s.mark_workspace_ready(&wid, total))
            .await?;
        self.bus.publish(ServerEvent::WorkspaceUpdated(ready));
        Ok(())
    }

    /// Um passo da criação. O erro é o texto que vai para `failure_reason`.
    async fn run_step(
        &self,
        step: usize,
        ws: &Workspace,
        repo: &Repository,
        repo_path: &Path,
        ws_path: &Path,
    ) -> std::result::Result<(), String> {
        match step {
            0 => {
                // Retomada depois de um crash entre o `git worktree add` e o registro do passo.
                let already = ws_path.join(".git").exists()
                    && self
                        .git
                        .branch_exists(repo_path, &ws.branch)
                        .await
                        .unwrap_or(false);
                if already {
                    return Ok(());
                }
                self.git
                    .create_worktree(CreateWorktree {
                        repo: repo_path,
                        path: ws_path,
                        branch: &ws.branch,
                        base: &ws.base_branch,
                    })
                    .await
                    .map_err(|e| e.to_string())
            }
            1 => {
                let repo = self
                    .runnable_repository(repo.clone(), ws_path)
                    .await
                    .map_err(|e| e.to_string())?;
                copy_files(repo_path, ws_path, &repo.copy_files)
                    .await
                    .map(|_: CopyReport| ())
                    .map_err(|e| e.to_string())
            }
            _ => {
                // Relido a cada passo: uma retomada pode começar daqui.
                let repo = self
                    .runnable_repository(repo.clone(), ws_path)
                    .await
                    .map_err(|e| e.to_string())?;
                let Some(script) = nonempty(&repo.setup_script) else {
                    return Ok(());
                };
                let r = run_script(&ScriptSpec {
                    script: script.to_string(),
                    cwd: ws_path.to_path_buf(),
                    env: self.script_env(ws, repo_path),
                    shell: None,
                    timeout: Some(self.config.setup_timeout),
                })
                .await
                .map_err(|e| e.to_string())?;
                self.save_setup_log(ws, &r.output_tail);
                if r.success {
                    Ok(())
                } else if r.timed_out {
                    Err(format!("the setup script timed out\n{}", r.output_tail))
                } else {
                    Err(format!(
                        "the setup script exited with code {}\n{}",
                        r.exit_code.map_or("?".into(), |c| c.to_string()),
                        r.output_tail
                    ))
                }
            }
        }
    }

    pub(crate) fn script_env(&self, ws: &Workspace, repo_path: &Path) -> Vec<(String, String)> {
        ScriptEnv {
            workspace_name: ws.name.clone(),
            workspace_path: PathBuf::from(&ws.path),
            root_path: repo_path.to_path_buf(),
            base_branch: ws.base_branch.clone(),
            port: ws.port_base.and_then(|p| u16::try_from(p).ok()),
        }
        .vars()
    }

    /// Arquiva: roda o script de archive, remove o worktree (a **branch fica**) e marca o
    /// workspace e as sessões como arquivados. Recusa se houver alterações não commitadas,
    /// a menos que `force`.
    pub async fn archive_workspace(&self, id: &str, force: bool) -> Result<ArchiveOutcome> {
        let ws = self.get_workspace(id).await?;
        if ws.kind == WorkspaceKind::Conductor {
            return Err(CoreError::Conflict(
                "the conductor workspace cannot be archived".into(),
            ));
        }
        match ws.state {
            WorkspaceState::Archived => {
                return Ok(ArchiveOutcome {
                    workspace: ws,
                    warning: None,
                });
            }
            WorkspaceState::Creating => {
                return Err(CoreError::Conflict(
                    "the workspace is still being created".into(),
                ));
            }
            WorkspaceState::Ready | WorkspaceState::Failed => {}
        }
        let repo = {
            let rid = ws.repository_id.clone();
            self.db(move |s| s.get_repository(&rid)).await?
        };
        let repo_path = PathBuf::from(&repo.path);
        let ws_path = PathBuf::from(&ws.path);
        let has_tree = ws_path.join(".git").exists();

        if has_tree && !force && self.git.is_dirty(&ws_path).await? {
            return Err(CoreError::Conflict(
                "the workspace has uncommitted changes; use force to discard them".into(),
            ));
        }

        // Um `aidle.json` não aprovado não impede arquivar: vale o script do banco.
        let config = self.resolve_config(repo, &ws_path).await?;
        let mut warning = (has_tree && config.file.is_some() && !config.trusted)
            .then(|| "aidle.json was not approved, so its archive script did not run".to_string());
        if has_tree && let Some(script) = nonempty(&config.repository.archive_script) {
            match run_script(&ScriptSpec {
                script: script.to_string(),
                cwd: ws_path.clone(),
                env: self.script_env(&ws, &repo_path),
                shell: None,
                timeout: Some(self.config.setup_timeout),
            })
            .await
            {
                Ok(r) if r.success => {}
                Ok(r) => warning = Some(format!("the archive script failed:\n{}", r.output_tail)),
                Err(e) => warning = Some(format!("the archive script did not run: {e}")),
            }
        }

        // O agente usa o worktree como cwd (e no Windows isso trava a remoção): encerra antes.
        self.stop_workspace_sessions(id).await?;
        self.remove_workspace_terminals(id);
        self.git.remove_worktree(&repo_path, &ws_path, true).await?;
        let wid = id.to_string();
        let archived = self.db(move |s| s.archive_workspace(&wid)).await?;
        self.bus
            .publish(ServerEvent::WorkspaceUpdated(archived.clone()));
        Ok(ArchiveOutcome {
            workspace: archived,
            warning,
        })
    }

    /// Na partida do daemon: um workspace `creating` não tem mais tarefa rodando. Vira `failed`
    /// no passo em que estava, e o usuário retoma com `retry_workspace_setup`.
    pub async fn reconcile_workspaces(&self) -> Result<usize> {
        let stuck = self
            .db(|s| {
                s.list_workspaces(&aidle_store::WorkspaceFilter::default())
                    .map(|v| {
                        v.into_iter()
                            .filter(|w| w.state == WorkspaceState::Creating)
                            .collect::<Vec<_>>()
                    })
            })
            .await?;
        let n = stuck.len();
        for ws in stuck {
            let step = SETUP_STEPS[(ws.setup_step as usize).min(SETUP_STEPS.len() - 1)];
            let id = ws.id.clone();
            let failed = self
                .db(move |s| {
                    s.mark_workspace_failed(&id, step, "the daemon restarted during creation")
                })
                .await?;
            self.bus.publish(ServerEvent::WorkspaceUpdated(failed));
        }
        Ok(n)
    }
}

#[cfg(test)]
mod title_tests {
    use super::title_from_message;

    #[test]
    fn takes_first_words() {
        assert_eq!(
            title_from_message("  Fix the login redirect\nmore details").as_deref(),
            Some("Fix the login redirect")
        );
    }

    #[test]
    fn strips_markdown_and_cuts_on_word() {
        let t = title_from_message(
            "## Please refactor the `session` store so that titles are generated automatically",
        )
        .unwrap();
        assert!(t.ends_with('…') && t.chars().count() <= 49, "{t}");
        assert!(!t.contains('`') && !t.contains('#'));
    }

    #[test]
    fn empty_gives_none() {
        assert_eq!(title_from_message("  \n "), None);
    }
}
