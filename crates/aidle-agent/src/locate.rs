// SPDX-License-Identifier: AGPL-3.0-or-later

//! Onde está o `claude` e se há login. Um app aberto pelo Finder tem um PATH mínimo, e quem
//! acabou de instalar pode não ter a pasta no PATH: "não achei no PATH" não basta para dizer
//! que não está instalado.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::Value;
use tokio::process::Command;
use tokio::time::timeout;

const SHELL_TIMEOUT: Duration = Duration::from_secs(5);
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);

/// O que se sabe sobre o agente nesta máquina.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentStatus {
    /// O executável encontrado; `None` se não está instalado.
    pub program: Option<PathBuf>,
    /// A pasta dele está no PATH, ou seja, `claude` funciona pelo nome.
    pub on_path: bool,
    /// `None` quando a CLI não sabe responder: na dúvida, não se afirma que falta o login.
    pub logged_in: Option<bool>,
}

/// Onde os instaladores costumam pôr o `claude`, a partir da pasta do usuário.
pub(crate) fn known_dirs(home: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![
        home.join(".local").join("bin"),
        home.join(".claude").join("local"),
    ];
    if cfg!(windows) {
        dirs.push(home.join("AppData").join("Roaming").join("npm"));
    } else {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
        dirs.push(home.join(".npm-global").join("bin"));
    }
    dirs
}

/// Procura `claude` em `dirs`, na ordem.
pub(crate) fn find_in(dirs: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    let joined = std::env::join_paths(dirs).ok()?;
    which::which_in("claude", Some(joined), ".").ok()
}

/// A busca barata, usada a cada início de agente: PATH e depois as pastas conhecidas.
pub(crate) fn find_quick() -> Option<PathBuf> {
    which::which("claude")
        .ok()
        .or_else(|| find_in(known_dirs(&std::env::home_dir()?)))
}

/// O PATH do shell de login, para quem instalou depois que o daemon subiu (nvm, npm com
/// prefixo próprio...). Custa o tempo de abrir um shell.
pub(crate) async fn find_in_login_shell() -> Option<PathBuf> {
    if cfg!(windows) {
        return None;
    }
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
    let run = Command::new(shell)
        .args(["-ilc", "printf '\\n__PATH__%s\\n' \"$PATH\""])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let out = timeout(SHELL_TIMEOUT, run).await.ok()?.ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let path = text.lines().find_map(|l| l.strip_prefix("__PATH__"))?;
    find_in(std::env::split_paths(path))
}

pub(crate) fn on_path(program: &Path, path: Option<&OsStr>) -> bool {
    let Some(dir) = program.parent() else {
        return false;
    };
    path.is_some_and(|p| std::env::split_paths(p).any(|d| d == dir))
}

/// O `claude` instalado pelo npm é um script que precisa do `node`, vizinho dele: se a pasta
/// não está no PATH, entra para o processo do agente. `None` se não precisa mudar nada.
pub(crate) fn path_with(program: &Path, path: Option<&OsStr>) -> Option<String> {
    let dir = program.parent().filter(|d| d.is_absolute())?;
    if on_path(program, path) {
        return None;
    }
    let rest = path.into_iter().flat_map(std::env::split_paths);
    std::env::join_paths(std::iter::once(dir.to_path_buf()).chain(rest))
        .ok()?
        .into_string()
        .ok()
}

/// Um comando do `claude` encontrado, com o PATH ajustado.
pub(crate) fn command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    if let Some(path) = path_with(program, std::env::var_os("PATH").as_deref()) {
        cmd.env("PATH", path);
    }
    cmd
}

/// A saída de `claude auth status`: JSON com `loggedIn`.
pub(crate) fn parse_auth(stdout: &str) -> Option<bool> {
    serde_json::from_str::<Value>(stdout.trim()).ok()?["loggedIn"].as_bool()
}

/// Pergunta à própria CLI, que conhece todas as formas de autenticação (assinatura, chave de
/// API, Bedrock...). Não fala com o modelo.
pub(crate) async fn logged_in(program: &Path) -> Option<bool> {
    let run = command(program)
        .args(["auth", "status"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let out = timeout(AUTH_TIMEOUT, run).await.ok()?.ok()?;
    parse_auth(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let file = dir.join(if cfg!(windows) {
            "claude.exe"
        } else {
            "claude"
        });
        std::fs::write(&file, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        file
    }

    #[test]
    fn finds_the_native_install_outside_the_path() {
        let home = tempfile::tempdir().unwrap();
        let program = install(&home.path().join(".local").join("bin"));
        assert_eq!(
            find_in(known_dirs(home.path()).into_iter().take(2)),
            Some(program)
        );
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(find_in([empty.path().to_path_buf()]), None);
    }

    #[test]
    fn adds_the_program_folder_to_the_path_only_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let program = dir.path().join("claude");
        let path = std::env::join_paths([other.path()]).unwrap();

        assert!(!on_path(&program, Some(&path)));
        let joined = path_with(&program, Some(&path)).unwrap();
        let dirs: Vec<_> = std::env::split_paths(&joined).collect();
        assert_eq!(dirs, [dir.path(), other.path()]);

        assert!(on_path(&program, Some(joined.as_ref())));
        assert_eq!(path_with(&program, Some(joined.as_ref())), None);
        assert_eq!(path_with(Path::new("claude"), Some(&path)), None);
    }

    #[test]
    fn reads_the_auth_status() {
        assert_eq!(parse_auth(r#"{"loggedIn": true}"#), Some(true));
        assert_eq!(
            parse_auth("{\n \"loggedIn\": false,\n \"authMethod\": \"none\"\n}\n"),
            Some(false)
        );
        assert_eq!(parse_auth("error: unknown command 'auth'"), None);
        assert_eq!(parse_auth(""), None);
        assert_eq!(parse_auth("{}"), None);
    }
}
