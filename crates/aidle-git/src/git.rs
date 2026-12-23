// SPDX-License-Identifier: AGPL-3.0-or-later
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use tokio::process::Command;

use crate::error::{GitError, Result};
use crate::names::validate_branch_name;

/// Informações detectadas ao registrar um repositório.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoInfo {
    /// Raiz do repositório (`git rev-parse --show-toplevel`).
    pub root: PathBuf,
    /// Nome da pasta da raiz.
    pub name: String,
    pub remote_url: Option<String>,
    /// `origin/HEAD` se existir; senão a branch atual; senão `main`.
    pub default_branch: String,
}

#[derive(Debug, Clone, Copy)]
pub struct CreateWorktree<'a> {
    pub repo: &'a Path,
    /// Diretório do worktree (não pode existir).
    pub path: &'a Path,
    /// Branch nova, criada a partir de `base`.
    pub branch: &'a str,
    /// Branch, tag ou commit de partida (`main`, `origin/main`).
    pub base: &'a str,
}

/// Fachada do `git`. Clonar é barato: todos os clones compartilham os mesmos locks.
#[derive(Clone, Default)]
pub struct Git {
    locks: Arc<Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>>,
}

impl Git {
    pub fn new() -> Self {
        Self::default()
    }

    /// Um mutex por repositório: worktrees compartilham o `.git`, e `worktree add/remove`
    /// simultâneos disputam locks internos do git.
    fn lock_for(&self, repo: &Path) -> Arc<tokio::sync::Mutex<()>> {
        let mut map = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        map.entry(repo.to_path_buf()).or_default().clone()
    }

    pub async fn detect_repo(&self, path: &Path) -> Result<RepoInfo> {
        let top = git(path, &["rev-parse", "--show-toplevel"])
            .await
            .map_err(|_| GitError::NotARepository(path.to_path_buf()))?;
        let root = PathBuf::from(top);
        let name = root
            .file_name()
            .map_or_else(|| "repo".into(), |n| n.to_string_lossy().into_owned());
        let remote_url = git(&root, &["remote", "get-url", "origin"]).await.ok();
        let default_branch = match git(
            &root,
            &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
        )
        .await
        {
            Ok(r) => r.strip_prefix("origin/").unwrap_or(&r).to_string(),
            Err(_) => git(&root, &["symbolic-ref", "--short", "HEAD"])
                .await
                .unwrap_or_else(|_| "main".into()),
        };
        Ok(RepoInfo {
            root,
            name,
            remote_url,
            default_branch,
        })
    }

    /// Branches locais e remotas (`main`, `origin/main`), sem `origin/HEAD`.
    pub async fn list_branches(&self, repo: &Path) -> Result<Vec<String>> {
        let out = git(
            repo,
            &[
                "for-each-ref",
                "--format=%(refname:short)",
                "refs/heads",
                "refs/remotes",
            ],
        )
        .await?;
        Ok(out
            .lines()
            .filter(|l| !l.is_empty() && *l != "origin" && !l.ends_with("/HEAD"))
            .map(String::from)
            .collect())
    }

    pub async fn branch_exists(&self, repo: &Path, branch: &str) -> Result<bool> {
        let r = format!("refs/heads/{branch}");
        Ok(git(repo, &["show-ref", "--verify", "--quiet", &r])
            .await
            .is_ok())
    }

    /// A referência (branch, tag ou commit) existe e aponta para um commit.
    pub async fn ref_exists(&self, repo: &Path, name: &str) -> Result<bool> {
        if name.is_empty() || name.starts_with('-') {
            return Ok(false);
        }
        let spec = format!("{name}^{{commit}}");
        Ok(git(repo, &["rev-parse", "--verify", "--quiet", &spec])
            .await
            .is_ok())
    }

    /// A base para comparar o trabalho de um worktree. Se `base` é uma branch local que está
    /// atrás de `origin/<base>` (o `main` local raramente é atualizado; o worktree nasce da
    /// remota), usa a remota: senão o diff mostraria tudo que entrou no `main` desde então.
    /// Só olha refs já buscadas, sem rede.
    pub(crate) async fn effective_base(&self, worktree: &Path, base: &str) -> String {
        if base.is_empty() || base.starts_with('-') || base.starts_with("origin/") {
            return base.to_string();
        }
        let local = format!("refs/heads/{base}");
        let remote = format!("refs/remotes/origin/{base}");
        for r in [&local, &remote] {
            if git(worktree, &["show-ref", "--verify", "--quiet", r])
                .await
                .is_err()
            {
                return base.to_string();
            }
        }
        let behind = git(worktree, &["merge-base", "--is-ancestor", &local, &remote])
            .await
            .is_ok();
        if behind {
            format!("origin/{base}")
        } else {
            base.to_string()
        }
    }

    /// Há alterações não commitadas (inclusive arquivos novos) no worktree.
    pub async fn is_dirty(&self, worktree: &Path) -> Result<bool> {
        Ok(!git(worktree, &["status", "--porcelain"]).await?.is_empty())
    }

    /// `git worktree add -b <branch> <path> <base>`.
    pub async fn create_worktree(&self, req: CreateWorktree<'_>) -> Result<()> {
        validate_branch_name(req.branch)?;
        git(req.repo, &["check-ref-format", "--branch", req.branch])
            .await
            .map_err(|_| GitError::InvalidName(format!("branch {:?}", req.branch)))?;
        if req.path.exists() {
            return Err(GitError::InvalidPath(format!(
                "{} already exists",
                req.path.display()
            )));
        }
        if let Some(parent) = req.path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let path = req.path.to_string_lossy();
        let start = self.fresh_start_point(req.repo, req.base).await;
        let lock = self.lock_for(req.repo);
        let _guard = lock.lock().await;
        // `--no-track`: partindo de `origin/x`, o git faria a branch nova acompanhar `origin/x`.
        git(
            req.repo,
            &[
                "worktree",
                "add",
                "--no-track",
                "-b",
                req.branch,
                &path,
                &start,
            ],
        )
        .await?;
        Ok(())
    }

    /// Ponto de partida mais novo para `base`. Faz `git fetch origin <base>` (best-effort:
    /// offline, sem remoto ou sem a branch lá, segue com o que existe) e, se a `base` local
    /// estiver atrás de `origin/<base>` (ex.: PRs mergeados no GitHub), usa a remota.
    /// Se a local tem commits que a remota não tem, ela é mantida.
    async fn fresh_start_point(&self, repo: &Path, base: &str) -> String {
        // `origin/main` → remoto `main`; `main` → `main`. Tags e commits não são candidatos.
        let short = base.strip_prefix("origin/").unwrap_or(base);
        let is_local = git(
            repo,
            &[
                "show-ref",
                "--verify",
                "--quiet",
                &format!("refs/heads/{short}"),
            ],
        )
        .await
        .is_ok();
        let is_remote = base.starts_with("origin/");
        if !is_local && !is_remote {
            return base.to_string();
        }
        if short.is_empty() || short.starts_with('-') {
            return base.to_string();
        }

        let fetch = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            git(repo, &["fetch", "--quiet", "origin", short]),
        )
        .await;
        if !matches!(fetch, Ok(Ok(_))) {
            return base.to_string();
        }
        if is_remote {
            return base.to_string(); // o fetch já atualizou `origin/<short>`
        }

        let remote = format!("refs/remotes/origin/{short}");
        if git(repo, &["show-ref", "--verify", "--quiet", &remote])
            .await
            .is_err()
        {
            return base.to_string();
        }
        // Local é ancestral da remota (atrás ou igual) → a remota é a mais nova.
        let behind = git(
            repo,
            &[
                "merge-base",
                "--is-ancestor",
                &format!("refs/heads/{short}"),
                &remote,
            ],
        )
        .await
        .is_ok();
        if behind {
            format!("origin/{short}")
        } else {
            base.to_string()
        }
    }

    /// Remove o worktree. A **branch é mantida** (o trabalho não se perde ao arquivar).
    /// Idempotente: se o diretório já sumiu, só limpa o registro deste worktree. Nunca usa
    /// `git worktree prune`, que apagaria registros que não são nossos (um disco desconectado).
    pub async fn remove_worktree(&self, repo: &Path, path: &Path, force: bool) -> Result<()> {
        let lock = self.lock_for(repo);
        let _guard = lock.lock().await;
        let p = path.to_string_lossy();
        let mut args = vec!["worktree", "remove"];
        if force {
            args.push("--force");
        }
        args.push(&p);
        let removed = git(repo, &args).await;
        // Sem o diretório, um erro quer dizer que não havia mais registro.
        if path.exists() {
            removed?;
        }
        Ok(())
    }

    /// Cria (uma vez) um repositório com um commit vazio, para trabalho que não é de projeto
    /// nenhum. Usa uma identidade própria: a do usuário pode nem estar configurada.
    pub async fn init_empty_repo(&self, path: &Path) -> Result<()> {
        let lock = self.lock_for(path);
        let _guard = lock.lock().await;
        tokio::fs::create_dir_all(path).await?;
        if !path.join(".git").exists() {
            git(path, &["init"]).await?;
        }
        if git(path, &["rev-parse", "--verify", "HEAD"]).await.is_err() {
            git(path, &["symbolic-ref", "HEAD", "refs/heads/main"]).await?;
            git(
                path,
                &[
                    "-c",
                    "user.name=Aidle",
                    "-c",
                    "user.email=aidle@localhost",
                    "-c",
                    "commit.gpgsign=false",
                    "commit",
                    "--allow-empty",
                    "--no-verify",
                    "-m",
                    "Aidle routines",
                ],
            )
            .await?;
        }
        Ok(())
    }

    /// `git branch -d` (ou `-D` com `force`).
    pub async fn delete_branch(&self, repo: &Path, branch: &str, force: bool) -> Result<()> {
        validate_branch_name(branch)?;
        let lock = self.lock_for(repo);
        let _guard = lock.lock().await;
        git(repo, &["branch", if force { "-D" } else { "-d" }, branch]).await?;
        Ok(())
    }
}

/// Roda `git` em `cwd` e devolve o stdout sem espaços nas pontas.
pub(crate) async fn git(cwd: &Path, args: &[&str]) -> Result<String> {
    let out = git_bytes(cwd, args).await?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// Como [`git`], mas devolve o stdout intacto (diffs e listas separadas por NUL).
pub(crate) async fn git_bytes(cwd: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = Command::new("git")
        // Caminhos longos no Windows; ignorado nos outros SOs.
        .args(["-c", "core.longpaths=true"])
        .args(args)
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(GitError::Command {
            args: args.join(" "),
            status: out.status.to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        })
    }
}
