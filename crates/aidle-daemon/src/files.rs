// SPDX-License-Identifier: AGPL-3.0-or-later

//! Leitura do worktree de um workspace: mudanças, árvore, conteúdo de arquivos e artifacts.
//! Tudo aqui é somente leitura, e nenhum caminho vindo de fora sai do worktree.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use aidle_git::{ChangeStatus, is_safe_relative};
use aidle_store::{Workspace, WorkspaceState};
use base64::Engine;
use serde::Serialize;
use ts_rs::TS;

use crate::core::Core;
use crate::error::{CoreError, Result};

const MAX_TEXT: usize = 400 * 1024;
const MAX_IMAGE: u64 = 5 * 1024 * 1024;
const MAX_ARTIFACTS: usize = 200;
const ARTIFACTS_DIR: &str = ".context";

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChangeDto {
    pub path: String,
    /// Nome anterior, quando renomeado.
    pub old_path: Option<String>,
    #[ts(type = "\"added\" | \"modified\" | \"deleted\" | \"renamed\"")]
    pub status: &'static str,
    pub additions: u32,
    pub deletions: u32,
    pub binary: bool,
    /// Ainda não está (todo) num commit.
    pub uncommitted: bool,
    /// Muda quando o arquivo no disco muda: a UI desmarca o "visto".
    pub stamp: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FileDiffDto {
    /// Diff unificado; vazio se binário.
    pub patch: String,
    pub binary: bool,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FileContentDto {
    #[ts(type = "\"utf8\" | \"base64\" | \"binary\"")]
    pub encoding: &'static str,
    /// Só para imagens (`base64`).
    pub mime: Option<String>,
    /// Vazio se binário.
    pub content: String,
    pub truncated: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ArtifactDto {
    /// Relativo ao worktree (começa com `.context/`).
    pub path: String,
    pub size: u64,
    /// Epoch ms.
    pub modified_at: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportedDto {
    /// Caminho absoluto da cópia.
    pub saved_to: String,
}

fn image_mime(path: &str) -> Option<&'static str> {
    let ext = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => return None,
    })
}

fn read(root: &Path, path: &str) -> Result<FileContentDto> {
    let missing = || CoreError::NotFound(format!("file not found: {path}"));
    if !is_safe_relative(path) {
        return Err(CoreError::Invalid(format!("invalid path: {path}")));
    }
    // Resolve os links antes de comparar: um link dentro do worktree pode apontar para fora.
    let root = root.canonicalize().map_err(|_| missing())?;
    let file = root.join(path).canonicalize().map_err(|_| missing())?;
    if !file.starts_with(&root) {
        return Err(CoreError::Invalid(format!(
            "path leaves the workspace: {path}"
        )));
    }
    let meta = file.metadata().map_err(|_| missing())?;
    if !meta.is_file() {
        return Err(missing());
    }
    let size = meta.len();
    let mime = image_mime(path);
    let binary = |truncated| FileContentDto {
        encoding: "binary",
        mime: None,
        content: String::new(),
        truncated,
        size,
    };
    if mime.is_some() && size > MAX_IMAGE {
        return Ok(binary(true));
    }
    let mut data = Vec::new();
    let limit = if mime.is_some() {
        MAX_IMAGE
    } else {
        MAX_TEXT as u64 + 1
    };
    std::io::Read::read_to_end(
        &mut std::io::Read::take(std::fs::File::open(&file).map_err(|_| missing())?, limit),
        &mut data,
    )
    .map_err(|e| CoreError::Internal(e.to_string()))?;
    if let Some(mime) = mime {
        return Ok(FileContentDto {
            encoding: "base64",
            mime: Some(mime.into()),
            content: base64::engine::general_purpose::STANDARD.encode(&data),
            truncated: false,
            size,
        });
    }
    if data.contains(&0) {
        return Ok(binary(false));
    }
    let truncated = data.len() > MAX_TEXT;
    data.truncate(MAX_TEXT);
    Ok(FileContentDto {
        encoding: "utf8",
        mime: None,
        content: String::from_utf8_lossy(&data).into_owned(),
        truncated,
        size,
    })
}

/// Copia um artifact para `dest`, sem sobrescrever nada: no conflito, vira `nome (1).ext`.
fn export(root: &Path, path: &str, dest: &Path) -> Result<ExportedDto> {
    let missing = || CoreError::NotFound(format!("file not found: {path}"));
    if !is_safe_relative(path) || !path.starts_with(".context/") {
        return Err(CoreError::Invalid(format!("not an artifact: {path}")));
    }
    let root = root.canonicalize().map_err(|_| missing())?;
    let file = root.join(path).canonicalize().map_err(|_| missing())?;
    // Só o que está em `.context/`, depois de resolver os links.
    if !file.starts_with(root.join(ARTIFACTS_DIR)) || !file.is_file() {
        return Err(CoreError::Invalid(format!("not an artifact: {path}")));
    }
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(missing)?;
    let mut src = std::fs::File::open(&file).map_err(|_| missing())?;
    save_new(dest, &name, &mut src)
}

/// Grava `src` em `dest/name` sem sobrescrever nada: no conflito, vira `nome (1).ext`.
pub(crate) fn save_new(
    dest: &Path,
    name: &str,
    src: &mut impl std::io::Read,
) -> Result<ExportedDto> {
    std::fs::create_dir_all(dest).map_err(|e| CoreError::Internal(e.to_string()))?;
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    for n in 0..1000 {
        let candidate = if n == 0 {
            name.to_string()
        } else {
            format!("{stem} ({n}){ext}")
        };
        let target = dest.join(&candidate);
        // `create_new` falha se já existe: sem corrida entre dois downloads.
        let Ok(mut out) = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        else {
            continue;
        };
        std::io::copy(src, &mut out).map_err(|e| CoreError::Internal(e.to_string()))?;
        return Ok(ExportedDto {
            saved_to: target.to_string_lossy().into_owned(),
        });
    }
    Err(CoreError::Conflict("too many copies of this file".into()))
}

/// A pasta Downloads do usuário (ou `AIDLE_DOWNLOADS_DIR`).
pub(crate) fn downloads_dir() -> Result<PathBuf> {
    std::env::var_os("AIDLE_DOWNLOADS_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join("Downloads")))
        .ok_or_else(|| CoreError::Internal("no home directory".into()))
}

fn walk(root: &Path, dir: &Path, depth: u32, out: &mut Vec<ArtifactDto>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= MAX_ARTIFACTS {
            return;
        }
        // `file_type` não segue links: um link para fora fica de fora.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        // O que o usuário anexou não é artifact do agente.
        if kind.is_dir() && path == root.join(crate::attachments::DIR) {
            continue;
        }
        if kind.is_dir() && depth < 6 {
            walk(root, &path, depth + 1, out);
        } else if kind.is_file()
            && let (Ok(meta), Ok(rel)) = (entry.metadata(), path.strip_prefix(root))
        {
            let modified_at = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis() as i64);
            let parts: Vec<_> = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect();
            out.push(ArtifactDto {
                path: parts.join("/"),
                size: meta.len(),
                modified_at,
            });
        }
    }
}

/// Data e tamanho do arquivo; vazio se ele não existe mais.
fn stamp(file: &Path) -> String {
    let Ok(meta) = file.symlink_metadata() else {
        return String::new();
    };
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    format!("{modified}-{}", meta.len())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))
}

impl Core {
    /// Workspace com worktree no disco (pronto, ou com o setup falho).
    pub(crate) async fn workspace_tree(&self, id: &str) -> Result<(Workspace, PathBuf)> {
        let ws = self.get_workspace(id).await?;
        let path = PathBuf::from(&ws.path);
        if ws.state == WorkspaceState::Archived || !path.join(".git").exists() {
            return Err(CoreError::Conflict(
                "the workspace has no worktree right now".into(),
            ));
        }
        Ok((ws, path))
    }

    pub async fn workspace_changes(&self, id: &str) -> Result<Vec<ChangeDto>> {
        let (ws, path) = self.workspace_tree(id).await?;
        let changes = self.git.changes(&path, &ws.base_branch).await?;
        Ok(changes
            .into_iter()
            .map(|c| ChangeDto {
                stamp: stamp(&path.join(&c.path)),
                path: c.path,
                old_path: c.old_path,
                status: match c.status {
                    ChangeStatus::Added => "added",
                    ChangeStatus::Modified => "modified",
                    ChangeStatus::Deleted => "deleted",
                    ChangeStatus::Renamed => "renamed",
                },
                additions: c.additions,
                deletions: c.deletions,
                binary: c.binary,
                uncommitted: c.uncommitted,
            })
            .collect())
    }

    pub async fn workspace_diff(&self, id: &str, file: &str) -> Result<FileDiffDto> {
        let (ws, path) = self.workspace_tree(id).await?;
        let d = self.git.file_diff(&path, &ws.base_branch, file).await?;
        Ok(FileDiffDto {
            patch: d.patch,
            binary: d.binary,
            truncated: d.truncated,
        })
    }

    pub async fn workspace_files(&self, id: &str) -> Result<Vec<String>> {
        let (_, path) = self.workspace_tree(id).await?;
        Ok(self.git.files(&path).await?)
    }

    pub async fn workspace_file(&self, id: &str, file: &str) -> Result<FileContentDto> {
        let (_, root) = self.workspace_tree(id).await?;
        let file = file.to_string();
        blocking(move || read(&root, &file)).await?
    }

    /// Copia um artifact para a pasta Downloads (ou `AIDLE_DOWNLOADS_DIR`).
    pub async fn export_artifact(&self, id: &str, file: &str) -> Result<ExportedDto> {
        let (_, root) = self.workspace_tree(id).await?;
        let dest = downloads_dir()?;
        let file = file.to_string();
        blocking(move || export(&root, &file, &dest)).await?
    }

    /// O que o agente guardou em `.context/`, do mais recente para o mais antigo.
    pub async fn workspace_artifacts(&self, id: &str) -> Result<Vec<ArtifactDto>> {
        let (_, root) = self.workspace_tree(id).await?;
        blocking(move || {
            let mut out = Vec::new();
            let dir = root.join(ARTIFACTS_DIR);
            if dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                walk(&root, &dir, 0, &mut out);
            }
            out.sort_by(|a, b| {
                b.modified_at
                    .cmp(&a.modified_at)
                    .then_with(|| a.path.cmp(&b.path))
            });
            out
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exporta_so_o_que_esta_em_context_e_nunca_sobrescreve() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("wt");
        let dest = tmp.path().join("Downloads");
        std::fs::create_dir_all(root.join(".context")).unwrap();
        std::fs::write(root.join(".context/grafico.png"), b"um").unwrap();
        std::fs::write(root.join("segredo.txt"), b"nao").unwrap();

        let first = export(&root, ".context/grafico.png", &dest).unwrap();
        assert!(first.saved_to.ends_with("grafico.png"));
        // o mesmo nome de novo não sobrescreve
        std::fs::write(root.join(".context/grafico.png"), b"dois").unwrap();
        let second = export(&root, ".context/grafico.png", &dest).unwrap();
        assert!(
            second.saved_to.ends_with("grafico (1).png"),
            "{}",
            second.saved_to
        );
        assert_eq!(std::fs::read(&first.saved_to).unwrap(), b"um");
        assert_eq!(std::fs::read(&second.saved_to).unwrap(), b"dois");

        // fora de `.context/`, fugindo da raiz ou inexistente
        for bad in [
            "segredo.txt",
            "../x",
            ".context/../segredo.txt",
            "/etc/hosts",
        ] {
            assert!(export(&root, bad, &dest).is_err(), "{bad}");
        }
        assert!(matches!(
            export(&root, ".context/nada.png", &dest),
            Err(CoreError::NotFound(_))
        ));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("segredo.txt"), root.join(".context/atalho"))
                .unwrap();
            assert!(export(&root, ".context/atalho", &dest).is_err());
        }
    }
}
