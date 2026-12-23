// SPDX-License-Identifier: AGPL-3.0-or-later

//! O que mudou num worktree em relação à branch base: commits, alterações não commitadas e
//! arquivos novos. A pasta `.context/` (artifacts do agente) fica de fora.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path};

use crate::error::{GitError, Result};
use crate::git::{Git, git, git_bytes};

const NOT_ARTIFACTS: &str = ":(exclude).context";
/// Diff e contagem de linhas param aqui, para um arquivo enorme não travar a UI.
const MAX_BYTES: usize = 400 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,
    /// Nome anterior, quando renomeado.
    pub old_path: Option<String>,
    pub status: ChangeStatus,
    pub additions: u32,
    pub deletions: u32,
    pub binary: bool,
    /// Ainda não está (todo) num commit.
    pub uncommitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    /// Diff unificado; vazio se binário.
    pub patch: String,
    pub binary: bool,
    pub truncated: bool,
}

/// Caminho relativo e sem `..`: o único formato aceito vindo de fora.
pub fn is_safe_relative(path: &str) -> bool {
    !path.is_empty()
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn fields(out: &[u8]) -> Vec<String> {
    out.split(|b| *b == 0)
        .map(|f| String::from_utf8_lossy(f).into_owned())
        .collect()
}

/// `(linhas, binário)` de um arquivo novo.
async fn count_lines(path: &Path) -> (u32, bool) {
    let Ok(meta) = tokio::fs::symlink_metadata(path).await else {
        return (0, false);
    };
    if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
        return (0, meta.is_file());
    }
    let Ok(data) = tokio::fs::read(path).await else {
        return (0, false);
    };
    if data.contains(&0) {
        return (0, true);
    }
    let newlines = data.iter().filter(|b| **b == b'\n').count();
    let unterminated = data.last().is_some_and(|b| *b != b'\n');
    ((newlines + usize::from(unterminated)) as u32, false)
}

impl Git {
    /// Commit de onde a branch saiu da base. Sem ancestral comum, a própria base.
    async fn fork_point(&self, worktree: &Path, base: &str) -> Result<String> {
        if !self.ref_exists(worktree, base).await? {
            return Err(GitError::InvalidName(format!(
                "base branch not found: {base:?}"
            )));
        }
        let base = self.effective_base(worktree, base).await;
        Ok(git(worktree, &["merge-base", &base, "HEAD"])
            .await
            .unwrap_or(base))
    }

    /// Arquivos novos sob `pathspec`.
    async fn untracked(&self, worktree: &Path, pathspec: &str) -> Result<Vec<String>> {
        let out = git_bytes(
            worktree,
            &[
                "ls-files",
                "-z",
                "--others",
                "--exclude-standard",
                "--",
                pathspec,
                NOT_ARTIFACTS,
            ],
        )
        .await?;
        Ok(fields(&out).into_iter().filter(|f| !f.is_empty()).collect())
    }

    pub async fn changes(&self, worktree: &Path, base: &str) -> Result<Vec<FileChange>> {
        let from = self.fork_point(worktree, base).await?;
        let diff = |format: &'static str| {
            let from = from.clone();
            async move {
                git_bytes(
                    worktree,
                    &[
                        "diff",
                        format,
                        "-z",
                        "-M",
                        "--no-ext-diff",
                        &from,
                        "--",
                        ".",
                        NOT_ARTIFACTS,
                    ],
                )
                .await
            }
        };

        // Os quatro comandos não dependem um do outro: rodam juntos.
        let (numstat, name_status, uncommitted, untracked) = tokio::try_join!(
            diff("--numstat"),
            diff("--name-status"),
            git_bytes(worktree, &["diff", "--name-only", "-z", "HEAD"]),
            self.untracked(worktree, "."),
        )?;

        // numstat: "a\td\tcaminho\0", ou "a\td\t\0velho\0novo\0" quando renomeado.
        let mut counts: HashMap<String, (u32, u32, bool)> = HashMap::new();
        let mut it = fields(&numstat).into_iter();
        while let Some(head) = it.next() {
            let mut parts = head.splitn(3, '\t');
            let (Some(a), Some(d), Some(mut path)) =
                (parts.next(), parts.next(), parts.next().map(String::from))
            else {
                continue;
            };
            if path.is_empty() {
                it.next();
                path = it.next().unwrap_or_default();
            }
            let binary = a == "-";
            counts.insert(
                path,
                (a.parse().unwrap_or(0), d.parse().unwrap_or(0), binary),
            );
        }

        let uncommitted: HashSet<String> = fields(&uncommitted).into_iter().collect();

        let mut files = Vec::new();
        let mut it = fields(&name_status).into_iter();
        while let Some(code) = it.next() {
            let Some(first) = it.next() else { break };
            let (status, old_path, path) = match code.chars().next() {
                Some('R') | Some('C') => (
                    ChangeStatus::Renamed,
                    Some(first),
                    it.next().unwrap_or_default(),
                ),
                Some('A') => (ChangeStatus::Added, None, first),
                Some('D') => (ChangeStatus::Deleted, None, first),
                _ => (ChangeStatus::Modified, None, first),
            };
            let (additions, deletions, binary) = counts.get(&path).copied().unwrap_or_default();
            files.push(FileChange {
                uncommitted: uncommitted.contains(&path),
                path,
                old_path,
                status,
                additions,
                deletions,
                binary,
            });
        }
        for path in untracked {
            let (additions, binary) = count_lines(&worktree.join(&path)).await;
            files.push(FileChange {
                path,
                old_path: None,
                status: ChangeStatus::Added,
                additions,
                deletions: 0,
                binary,
                uncommitted: true,
            });
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(files)
    }

    /// Nome anterior de um arquivo renomeado desde `from`.
    async fn renamed_from(
        &self,
        worktree: &Path,
        from: &str,
        path: &str,
    ) -> Result<Option<String>> {
        let out = git_bytes(
            worktree,
            &[
                "diff",
                "--name-status",
                "-z",
                "-M",
                "--no-ext-diff",
                "--diff-filter=R",
                from,
            ],
        )
        .await?;
        // "R100\0velho\0novo\0", repetido
        Ok(fields(&out)
            .as_chunks::<3>()
            .0
            .iter()
            .find(|c| c[2] == path)
            .map(|c| c[1].clone()))
    }

    pub async fn file_diff(&self, worktree: &Path, base: &str, path: &str) -> Result<FileDiff> {
        if !is_safe_relative(path) {
            return Err(GitError::InvalidPath(path.into()));
        }
        let from = self.fork_point(worktree, base).await?;
        let patch = if self
            .untracked(worktree, path)
            .await?
            .iter()
            .any(|p| p == path)
        {
            new_file_patch(&worktree.join(path)).await
        } else {
            // Para um renomeado, o nome antigo precisa entrar no pathspec.
            let old = self.renamed_from(worktree, &from, path).await?;
            let mut args = vec![
                "--literal-pathspecs",
                "diff",
                "-M",
                // nada de comandos configurados no repositório (diff externo, textconv)
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                &from,
                "--",
                path,
            ];
            if let Some(old) = &old {
                args.push(old);
            }
            Some(git_bytes(worktree, &args).await?)
        };
        let Some(mut patch) = patch else {
            return Ok(FileDiff {
                patch: String::new(),
                binary: true,
                truncated: false,
            });
        };
        let truncated = patch.len() > MAX_BYTES;
        patch.truncate(MAX_BYTES);
        let patch = String::from_utf8_lossy(&patch).into_owned();
        let binary = patch.lines().any(|l| l.starts_with("Binary files "));
        Ok(FileDiff {
            patch: if binary { String::new() } else { patch },
            binary,
            truncated,
        })
    }

    /// Arquivos do worktree (rastreados e novos, sem os ignorados).
    pub async fn files(&self, worktree: &Path) -> Result<Vec<String>> {
        let out = git_bytes(
            worktree,
            &[
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
                "--",
                ".",
                NOT_ARTIFACTS,
            ],
        )
        .await?;
        let mut files: Vec<String> = fields(&out)
            .into_iter()
            // um arquivo apagado e ainda não commitado continua no índice
            .filter(|f| !f.is_empty() && worktree.join(f).symlink_metadata().is_ok())
            .collect();
        files.sort();
        files.dedup();
        Ok(files)
    }
}

/// Um arquivo ainda não rastreado, no formato de diff. `None` se for binário.
async fn new_file_patch(path: &Path) -> Option<Vec<u8>> {
    let meta = tokio::fs::symlink_metadata(path).await.ok()?;
    // um link novo não é seguido: o destino pode estar fora do worktree
    if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
        return None;
    }
    let data = tokio::fs::read(path).await.ok()?;
    if data.contains(&0) {
        return None;
    }
    let (lines, _) = count_lines(path).await;
    let mut patch = format!("@@ -0,0 +1,{lines} @@\n").into_bytes();
    for line in data.split_inclusive(|b| *b == b'\n') {
        patch.push(b'+');
        patch.extend_from_slice(line);
    }
    Some(patch)
}
