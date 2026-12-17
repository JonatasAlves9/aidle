// SPDX-License-Identifier: AGPL-3.0-or-later

//! Arquivos que o usuário anexa a uma mensagem. Ficam no worktree, em `.context/attachments/`,
//! para o agente ler pelo caminho. A pasta se ignora no git.

use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;
use uuid::Uuid;

use crate::core::Core;
use crate::error::{CoreError, Result};

pub(crate) const DIR: &str = ".context/attachments";
pub(crate) const MAX_BYTES: usize = 10 * 1024 * 1024;
const MAX_NAME: usize = 80;

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AttachmentDto {
    /// Relativo ao worktree.
    pub path: String,
}

/// Só o último componente, sem nada que atrapalhe num caminho. A extensão é preservada.
fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: Vec<char> = last
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || ".-_".contains(c) {
                c
            } else {
                '-'
            }
        })
        .skip_while(|c| *c == '.')
        .collect();
    let skip = clean.len().saturating_sub(MAX_NAME);
    let short: String = clean[skip..].iter().collect();
    let short = short.trim_start_matches('.').trim_end_matches('.');
    if short.is_empty() {
        "file".into()
    } else {
        short.into()
    }
}

/// Cria `rel` dentro de `root`, recusando links: o repositório pode trazer um que aponte para fora.
fn make_dirs(root: &Path, rel: &str) -> Result<PathBuf> {
    let mut dir = root.to_path_buf();
    for part in rel.split('/') {
        dir.push(part);
        match dir.symlink_metadata() {
            Ok(m) if m.is_dir() => {}
            Ok(_) => {
                return Err(CoreError::Conflict(format!(
                    "{rel} is not a plain folder in this workspace"
                )));
            }
            Err(_) => std::fs::create_dir(&dir).map_err(io)?,
        }
    }
    Ok(dir)
}

fn io(e: std::io::Error) -> CoreError {
    CoreError::Internal(format!("could not save the attachment: {e}"))
}

fn save(root: &Path, name: &str, data: &[u8]) -> Result<AttachmentDto> {
    let dir = make_dirs(root, DIR)?;
    let ignore = dir.join(".gitignore");
    if ignore.symlink_metadata().is_err() {
        std::fs::write(ignore, "*\n").map_err(io)?;
    }
    // Uma pasta por anexo: o nome original continua, sem colidir.
    let folder = Uuid::new_v4().simple().to_string();
    let name = safe_name(name);
    let target = make_dirs(root, &format!("{DIR}/{folder}"))?.join(&name);
    std::fs::write(target, data).map_err(io)?;
    Ok(AttachmentDto {
        path: format!("{DIR}/{folder}/{name}"),
    })
}

impl Core {
    pub async fn add_attachment(
        &self,
        workspace_id: &str,
        name: &str,
        data: Vec<u8>,
    ) -> Result<AttachmentDto> {
        let (_, root) = self.workspace_tree(workspace_id).await?;
        let name = name.to_string();
        tokio::task::spawn_blocking(move || save(&root, &name, &data))
            .await
            .map_err(|e| CoreError::Internal(e.to_string()))?
    }
}

#[cfg(test)]
mod tests {
    use super::safe_name;

    #[test]
    fn nome_do_anexo_nao_sai_da_pasta() {
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("C:\\x\\a b.png"), "a-b.png");
        assert_eq!(safe_name(".."), "file");
        assert_eq!(safe_name(".env"), "env");
        assert_eq!(safe_name("captura de tela é.png"), "captura-de-tela-é.png");
        let long = format!("{}.png", "a".repeat(200));
        assert_eq!(safe_name(&long).chars().count(), 80);
        assert!(safe_name(&long).ends_with(".png"));
    }
}
