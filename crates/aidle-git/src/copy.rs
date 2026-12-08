// SPDX-License-Identifier: AGPL-3.0-or-later
use std::path::{Component, Path, PathBuf};

use crate::error::{GitError, Result};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CopyReport {
    pub copied: Vec<String>,
    /// Entradas que não existem na origem: não é erro (um `.env` opcional, por exemplo).
    pub missing: Vec<String>,
}

/// Copia arquivos (ou pastas, recursivamente) de `from` para `to`, mantendo o caminho relativo.
///
/// Só aceita caminhos relativos sem `..` e fora de `.git`. Links simbólicos são ignorados, para
/// a cópia nunca sair do repositório.
pub async fn copy_files(from: &Path, to: &Path, entries: &[String]) -> Result<CopyReport> {
    let (from, to, entries) = (from.to_path_buf(), to.to_path_buf(), entries.to_vec());
    tokio::task::spawn_blocking(move || copy_blocking(&from, &to, &entries))
        .await
        .map_err(|e| std::io::Error::other(e.to_string()))?
}

fn copy_blocking(from: &Path, to: &Path, entries: &[String]) -> Result<CopyReport> {
    let mut report = CopyReport::default();
    for entry in entries {
        let rel = checked_relative(entry)?;
        let src = from.join(&rel);
        match std::fs::symlink_metadata(&src) {
            Ok(meta) if meta.file_type().is_symlink() => report.missing.push(entry.clone()),
            Ok(meta) if meta.is_dir() => {
                copy_dir(&src, &to.join(&rel))?;
                report.copied.push(entry.clone());
            }
            Ok(_) => {
                copy_one(&src, &to.join(&rel))?;
                report.copied.push(entry.clone());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                report.missing.push(entry.clone())
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(report)
}

fn checked_relative(entry: &str) -> Result<PathBuf> {
    let p = Path::new(entry);
    let mut comps = p.components().peekable();
    let ok = comps.peek().is_some()
        && !entry.starts_with(['/', '\\'])
        && p.components().all(|c| matches!(c, Component::Normal(_)))
        && !matches!(p.components().next(), Some(Component::Normal(n)) if n == ".git");
    if ok {
        Ok(p.to_path_buf())
    } else {
        Err(GitError::InvalidPath(format!(
            "{entry:?}: use a relative path inside the repository"
        )))
    }
}

fn copy_one(src: &Path, dst: &Path) -> std::io::Result<()> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(src, dst).map(|_| ())
}

fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else if ty.is_file() {
            std::fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}
