// SPDX-License-Identifier: AGPL-3.0-or-later

//! Abrir o worktree num editor instalado. Só os programas desta lista podem ser abertos: o que
//! vem de fora é o `id`, nunca um comando.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::core::Core;
use crate::error::{CoreError, Result};

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct EditorDto {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct OpenWorkspaceBody {
    pub editor: String,
}

struct Editor {
    id: &'static str,
    name: &'static str,
    /// Nomes do `.app` no macOS.
    apps: &'static [&'static str],
    /// Comando no `PATH`, fora do macOS.
    command: &'static str,
}

const fn editor(
    id: &'static str,
    name: &'static str,
    apps: &'static [&'static str],
    command: &'static str,
) -> Editor {
    Editor {
        id,
        name,
        apps,
        command,
    }
}

/// Na ordem de preferência: o primeiro instalado é o padrão de quem não escolheu.
const EDITORS: &[Editor] = &[
    editor("vscode", "VS Code", &["Visual Studio Code"], "code"),
    editor("cursor", "Cursor", &["Cursor"], "cursor"),
    editor("windsurf", "Windsurf", &["Windsurf"], "windsurf"),
    editor(
        "antigravity",
        "Antigravity",
        &["Antigravity"],
        "antigravity",
    ),
    editor("zed", "Zed", &["Zed"], "zed"),
    editor("sublime", "Sublime Text", &["Sublime Text"], "subl"),
    editor(
        "idea",
        "IntelliJ IDEA",
        &[
            "IntelliJ IDEA",
            "IntelliJ IDEA CE",
            "IntelliJ IDEA Ultimate",
        ],
        "idea",
    ),
    editor("webstorm", "WebStorm", &["WebStorm"], "webstorm"),
    editor("pycharm", "PyCharm", &["PyCharm", "PyCharm CE"], "pycharm"),
    editor("rustrover", "RustRover", &["RustRover"], "rustrover"),
    editor(
        "android-studio",
        "Android Studio",
        &["Android Studio"],
        "studio",
    ),
    editor("xcode", "Xcode", &["Xcode"], ""),
];

/// A pasta no gerenciador de arquivos do sistema, sempre disponível.
const FOLDER: &str = "folder";
const FOLDER_NAME: &str = if cfg!(target_os = "macos") {
    "Finder"
} else {
    "File manager"
};

fn app_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("/Applications")];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join("Applications"));
    }
    dirs
}

fn find_app(editor: &Editor, dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter()
        .flat_map(|d| editor.apps.iter().map(|a| d.join(format!("{a}.app"))))
        .find(|p| p.is_dir())
}

fn find_command(name: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    let names: &[String] = &if cfg!(windows) {
        vec![format!("{name}.exe"), format!("{name}.cmd")]
    } else {
        vec![name.to_string()]
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

/// O que executar para abrir `dir` com `editor`, se ele estiver instalado.
fn launcher(editor: &Editor, dir: &Path) -> Option<std::process::Command> {
    if cfg!(target_os = "macos") {
        let app = find_app(editor, &app_dirs())?;
        let mut cmd = std::process::Command::new("/usr/bin/open");
        cmd.arg("-a").arg(app).arg(dir);
        Some(cmd)
    } else {
        let mut cmd = std::process::Command::new(find_command(editor.command)?);
        cmd.arg(dir);
        Some(cmd)
    }
}

fn folder_launcher(dir: &Path) -> std::process::Command {
    let program = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut cmd = std::process::Command::new(program);
    cmd.arg(dir);
    cmd
}

fn installed() -> Vec<EditorDto> {
    EDITORS
        .iter()
        .filter(|e| launcher(e, Path::new(".")).is_some())
        .map(|e| (e.id, e.name))
        .chain([(FOLDER, FOLDER_NAME)])
        .map(|(id, name)| EditorDto {
            id: id.into(),
            name: name.into(),
        })
        .collect()
}

impl Core {
    pub async fn editors(&self) -> Result<Vec<EditorDto>> {
        tokio::task::spawn_blocking(installed)
            .await
            .map_err(|e| CoreError::Internal(e.to_string()))
    }

    pub async fn open_workspace(&self, id: &str, editor: &str) -> Result<()> {
        let (_, path) = self.workspace_tree(id).await?;
        let mut cmd = if editor == FOLDER {
            folder_launcher(&path)
        } else {
            EDITORS
                .iter()
                .find(|e| e.id == editor)
                .and_then(|e| launcher(e, &path))
                .ok_or_else(|| CoreError::Invalid(format!("editor not installed: {editor}")))?
        };
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| CoreError::Internal(format!("could not open the editor: {e}")))?;
        // Colhe o processo quando ele sair, sem segurar a resposta.
        std::thread::spawn(move || child.wait());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acha_o_app_por_qualquer_um_dos_nomes() {
        let dir = tempfile::tempdir().unwrap();
        let idea = EDITORS.iter().find(|e| e.id == "idea").unwrap();
        let dirs = [dir.path().to_path_buf()];
        assert_eq!(find_app(idea, &dirs), None);
        let app = dir.path().join("IntelliJ IDEA CE.app");
        std::fs::create_dir(&app).unwrap();
        assert_eq!(find_app(idea, &dirs), Some(app));
    }
}
