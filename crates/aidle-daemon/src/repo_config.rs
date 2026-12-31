// SPDX-License-Identifier: AGPL-3.0-or-later

//! `aidle.json`: a configuração versionada no repositório, que sobrescreve a do banco.
//!
//! O arquivo é lido do worktree e vem da branch em uso, que pode ser de terceiros. Como ele
//! define comandos, nada nele vale antes de o usuário aprovar exatamente aquele conteúdo.

use std::io::Read;
use std::path::Path;

use aidle_store::{NamedScript, Repository, clean_named_scripts};
use serde::Deserialize;

use crate::core::Core;
use crate::error::{CoreError, Result};
use crate::guardrails::Rules;

pub const CONFIG_FILE: &str = "aidle.json";
const MAX_BYTES: u64 = 64 * 1024;

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FileConfig {
    scripts: Scripts,
    copy: Option<Vec<String>>,
    /// Scripts com nome; se presente, substitui os do banco.
    #[serde(rename = "namedScripts")]
    named_scripts: Option<Vec<NamedScript>>,
    guardrails: Rules,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Scripts {
    setup: Option<String>,
    run: Option<String>,
    archive: Option<String>,
}

impl FileConfig {
    /// Campo presente no arquivo vence o do banco; um script vazio desliga o do banco.
    fn apply(self, mut repo: Repository) -> Repository {
        let s = self.scripts;
        repo.setup_script = s.setup.or(repo.setup_script);
        repo.run_script = s.run.or(repo.run_script);
        repo.archive_script = s.archive.or(repo.archive_script);
        repo.copy_files = self.copy.unwrap_or(repo.copy_files);
        // já foi conferido ao ler o arquivo; aqui só se tiram os espaços das pontas dos nomes
        repo.named_scripts = self
            .named_scripts
            .and_then(|l| clean_named_scripts(l).ok())
            .unwrap_or(repo.named_scripts);
        repo
    }
}

/// O que vale para um workspace, para a UI mostrar.
#[derive(Debug, Clone)]
pub struct RepoConfig {
    /// Conteúdo do `aidle.json`, se houver um legível.
    pub file: Option<String>,
    pub trusted: bool,
    /// O arquivo existe mas não pode ser usado.
    pub error: Option<String>,
    /// O repositório com o arquivo aplicado, se aprovado; senão, só o que está no banco.
    pub repository: Repository,
    /// Regras de guardrails do arquivo; vazias enquanto ele não for aprovado.
    pub guardrails: Rules,
}

/// `Ok(None)` se não há arquivo. Links simbólicos são recusados, para não ler fora do worktree.
fn read(worktree: &Path) -> std::result::Result<Option<String>, String> {
    let path = worktree.join(CONFIG_FILE);
    let meta = match std::fs::symlink_metadata(&path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("could not read {CONFIG_FILE}: {e}")),
    };
    if !meta.is_file() {
        return Err(format!("{CONFIG_FILE} must be a regular file"));
    }
    let mut text = String::new();
    std::fs::File::open(&path)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_string(&mut text))
        .map_err(|e| format!("could not read {CONFIG_FILE}: {e}"))?;
    if text.len() as u64 > MAX_BYTES {
        return Err(format!("{CONFIG_FILE} is larger than 64 KB"));
    }
    Ok(Some(text))
}

fn parse(text: &str) -> std::result::Result<FileConfig, String> {
    let file: FileConfig =
        serde_json::from_str(text).map_err(|e| format!("invalid {CONFIG_FILE}: {e}"))?;
    file.guardrails
        .validate()
        .map_err(|e| format!("invalid {CONFIG_FILE}: {e}"))?;
    if let Some(scripts) = &file.named_scripts {
        clean_named_scripts(scripts.clone()).map_err(|e| format!("invalid {CONFIG_FILE}: {e}"))?;
    }
    Ok(file)
}

impl Core {
    pub(crate) async fn resolve_config(
        &self,
        repo: Repository,
        worktree: &Path,
    ) -> Result<RepoConfig> {
        let mut config = RepoConfig {
            file: None,
            trusted: false,
            error: None,
            repository: repo,
            guardrails: Rules::default(),
        };
        let text = match read(worktree) {
            Ok(Some(text)) => text,
            Ok(None) => return Ok(config),
            Err(e) => {
                config.error = Some(e);
                return Ok(config);
            }
        };
        config.file = Some(text.clone());
        match parse(&text) {
            Err(e) => config.error = Some(e),
            Ok(file) => {
                let rid = config.repository.id.clone();
                config.trusted = self.db(move |s| s.is_config_trusted(&rid, &text)).await?;
                if config.trusted {
                    config.guardrails = file.guardrails.clone();
                    config.repository = file.apply(config.repository);
                }
            }
        }
        Ok(config)
    }

    /// O repositório com a configuração que pode ser executada. Falha se há um `aidle.json`
    /// que não pode ser usado: seguir só com o banco esconderia o problema.
    pub(crate) async fn runnable_repository(
        &self,
        repo: Repository,
        worktree: &Path,
    ) -> Result<Repository> {
        let config = self.resolve_config(repo, worktree).await?;
        if let Some(e) = config.error {
            return Err(CoreError::Conflict(e));
        }
        if config.file.is_some() && !config.trusted {
            return Err(CoreError::Conflict(format!(
                "{CONFIG_FILE} has not been approved; review it before it can run"
            )));
        }
        Ok(config.repository)
    }

    pub async fn workspace_config(&self, workspace_id: &str) -> Result<RepoConfig> {
        let ws = self.get_workspace(workspace_id).await?;
        let repo = self.get_repository(&ws.repository_id).await?;
        self.resolve_config(repo, Path::new(&ws.path)).await
    }

    /// Aprova o `aidle.json` do workspace. `content` é o que o usuário viu: se o arquivo mudou
    /// desde então, nada é aprovado.
    pub async fn trust_workspace_config(
        &self,
        workspace_id: &str,
        content: String,
    ) -> Result<RepoConfig> {
        let ws = self.get_workspace(workspace_id).await?;
        let current = read(Path::new(&ws.path)).map_err(CoreError::Conflict)?;
        if current.as_deref() != Some(content.as_str()) {
            return Err(CoreError::Conflict(format!(
                "{CONFIG_FILE} changed; review it again"
            )));
        }
        parse(&content).map_err(CoreError::Invalid)?;
        let rid = ws.repository_id.clone();
        self.db(move |s| s.trust_config(&rid, &content)).await?;
        self.workspace_config(workspace_id).await
    }
}
