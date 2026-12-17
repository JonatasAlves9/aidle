// SPDX-License-Identifier: AGPL-3.0-or-later
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

use crate::error::Result;

/// Quanto da saída fica guardado (o fim, onde costuma estar o erro).
const TAIL_BYTES: usize = 16 * 1024;

/// Variáveis injetadas nos scripts (docs/architecture.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptEnv {
    pub workspace_name: String,
    pub workspace_path: PathBuf,
    pub root_path: PathBuf,
    pub base_branch: String,
    pub port: Option<u16>,
}

impl ScriptEnv {
    pub fn vars(&self) -> Vec<(String, String)> {
        let mut v = vec![
            ("WORKSPACE_NAME".into(), self.workspace_name.clone()),
            (
                "WORKSPACE_PATH".into(),
                self.workspace_path.to_string_lossy().into_owned(),
            ),
            (
                "ROOT_PATH".into(),
                self.root_path.to_string_lossy().into_owned(),
            ),
            ("BASE_BRANCH".into(), self.base_branch.clone()),
        ];
        if let Some(p) = self.port {
            v.push(("PORT".into(), p.to_string()));
        }
        v
    }
}

#[derive(Debug, Clone)]
pub struct ScriptSpec {
    pub script: String,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    /// Shell explícito (`bash`, `pwsh`, `cmd`...). Vazio: `sh` em Unix, PowerShell no Windows.
    pub shell: Option<String>,
    pub timeout: Option<Duration>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptResult {
    /// `None` se foi encerrado por sinal ou por timeout.
    pub exit_code: Option<i32>,
    pub success: bool,
    pub timed_out: bool,
    /// Fim da saída combinada (stdout e stderr), no máximo 16 KiB.
    pub output_tail: String,
}

/// Programa e argumentos que antecedem o texto do script.
fn shell_invocation(shell: Option<&str>) -> (String, &'static [&'static str]) {
    let name = shell.unwrap_or(if cfg!(windows) { "powershell" } else { "sh" });
    let stem = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let args: &[&str] = match stem.as_str() {
        "cmd" => &["/C"],
        "powershell" | "pwsh" => &["-NoProfile", "-NonInteractive", "-Command"],
        _ => &["-c"],
    };
    (name.to_string(), args)
}

/// Roda um script de repositório (setup, run, archive) e espera terminar.
///
/// Erro só para falha ao iniciar o shell; script que sai com código diferente de zero volta
/// como `Ok` com `success = false`. No timeout o shell é morto, mas processos netos podem
/// sobreviver (sem grupo de processos por enquanto).
pub async fn run_script(spec: &ScriptSpec) -> Result<ScriptResult> {
    let (program, prefix) = shell_invocation(spec.shell.as_deref());
    let mut child = Command::new(program)
        .args(prefix)
        .arg(&spec.script)
        .current_dir(&spec.cwd)
        .envs(spec.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;

    let out = tokio::spawn(read_tail(child.stdout.take().expect("stdout piped")));
    let err = tokio::spawn(read_tail(child.stderr.take().expect("stderr piped")));

    let (status, timed_out) = match spec.timeout {
        Some(t) => match tokio::time::timeout(t, child.wait()).await {
            Ok(s) => (Some(s?), false),
            Err(_) => {
                child.kill().await?;
                (None, true)
            }
        },
        None => (Some(child.wait().await?), false),
    };

    let mut tail = out.await.unwrap_or_default();
    tail.extend(err.await.unwrap_or_default());
    let start = tail.len().saturating_sub(TAIL_BYTES);
    Ok(ScriptResult {
        exit_code: status.and_then(|s| s.code()),
        success: status.is_some_and(|s| s.success()),
        timed_out,
        output_tail: String::from_utf8_lossy(&tail[start..]).into_owned(),
    })
}

/// Lê até o fim, guardando só os últimos `TAIL_BYTES`.
async fn read_tail(mut r: impl AsyncRead + Unpin) -> Vec<u8> {
    let mut tail: Vec<u8> = Vec::new();
    let mut buf = [0u8; 4096];
    while let Ok(n) = r.read(&mut buf).await {
        if n == 0 {
            break;
        }
        tail.extend_from_slice(&buf[..n]);
        if tail.len() > 2 * TAIL_BYTES {
            tail.drain(..tail.len() - TAIL_BYTES);
        }
    }
    tail
}

#[cfg(test)]
mod tests {
    use super::shell_invocation;

    #[test]
    fn escolhe_argumentos_pelo_shell() {
        assert_eq!(shell_invocation(Some("bash")).1, ["-c"]);
        assert_eq!(shell_invocation(Some("/usr/bin/zsh")).1, ["-c"]);
        assert_eq!(shell_invocation(Some("cmd.exe")).1, ["/C"]);
        assert_eq!(shell_invocation(Some("pwsh")).1[2], "-Command");
        assert_eq!(shell_invocation(Some("PowerShell.EXE")).1[2], "-Command");
        let (default, _) = shell_invocation(None);
        assert_eq!(default, if cfg!(windows) { "powershell" } else { "sh" });
    }
}
