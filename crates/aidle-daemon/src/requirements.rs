// SPDX-License-Identifier: AGPL-3.0-or-later

//! O que a máquina precisa ter para o Aidle funcionar: o que a tela de primeiro uso mostra.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use aidle_agent::AgentStatus;
use serde::Serialize;
use tokio::process::Command;
use ts_rs::TS;

use crate::core::Core;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RequirementsDto {
    /// Nada obrigatório falta.
    pub ready: bool,
    /// `macos`, `windows` ou `linux`, para os comandos certos.
    pub platform: String,
    pub claude_installed: bool,
    /// `null` se a CLI não soube responder.
    pub claude_logged_in: Option<bool>,
    /// Caminho do executável, quando `claude` não funciona pelo nome num terminal.
    pub claude_path: Option<String>,
    pub git_installed: bool,
    /// Opcional: só os pull requests dependem dele.
    pub gh_installed: bool,
}

impl RequirementsDto {
    fn new(claude: AgentStatus, git_installed: bool, gh_installed: bool) -> Self {
        let claude_installed = claude.program.is_some();
        Self {
            ready: git_installed && claude_installed && claude.logged_in != Some(false),
            platform: std::env::consts::OS.into(),
            claude_installed,
            claude_logged_in: claude.logged_in,
            claude_path: claude
                .program
                .filter(|_| !claude.on_path)
                .map(|p| p.to_string_lossy().into_owned()),
            git_installed,
            gh_installed,
        }
    }
}

async fn succeeds(program: &Path, arg: &str) -> bool {
    let run = Command::new(program)
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .status();
    matches!(
        tokio::time::timeout(Duration::from_secs(10), run).await,
        Ok(Ok(status)) if status.success()
    )
}

/// No macOS sem as Command Line Tools, `/usr/bin/git` existe mas só abre o instalador da
/// Apple: pergunta antes ao `xcode-select`, que não abre nada.
async fn has_git() -> bool {
    let Ok(git) = which::which("git") else {
        return false;
    };
    if cfg!(target_os = "macos")
        && git == Path::new("/usr/bin/git")
        && !succeeds(Path::new("/usr/bin/xcode-select"), "-p").await
    {
        return false;
    }
    succeeds(&git, "--version").await
}

impl Core {
    /// Confere tudo de novo a cada chamada.
    pub async fn requirements(&self) -> RequirementsDto {
        let gh = match &self.config.gh_program {
            Some(p) => which::which(p).is_ok(),
            None => which::which("gh").is_ok(),
        };
        let (claude, git) = tokio::join!(self.agent.status(), has_git());
        RequirementsDto::new(claude, git, gh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claude(installed: bool, logged_in: Option<bool>) -> AgentStatus {
        AgentStatus {
            program: installed.then(|| "/home/u/.local/bin/claude".into()),
            on_path: false,
            logged_in,
        }
    }

    #[test]
    fn is_ready_only_with_git_and_a_logged_in_claude() {
        let ready = |c, git| RequirementsDto::new(c, git, false).ready;
        assert!(ready(claude(true, Some(true)), true));
        // uma CLI que não informa o login não prende ninguém na tela
        assert!(ready(claude(true, None), true));
        assert!(!ready(claude(true, Some(false)), true));
        assert!(!ready(claude(false, None), true));
        assert!(!ready(claude(true, Some(true)), false));
    }

    #[test]
    fn sends_the_path_only_when_claude_is_not_on_it() {
        let dto = RequirementsDto::new(claude(true, Some(false)), true, true);
        assert_eq!(
            dto.claude_path.as_deref(),
            Some("/home/u/.local/bin/claude")
        );
        let on_path = AgentStatus {
            on_path: true,
            ..claude(true, Some(false))
        };
        assert_eq!(RequirementsDto::new(on_path, true, true).claude_path, None);
    }
}
