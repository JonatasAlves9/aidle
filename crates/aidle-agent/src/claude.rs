// SPDX-License-Identifier: AGPL-3.0-or-later
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

use crate::catalog::{self, Catalog, McpScope};
use crate::event::AgentEvent;
use crate::locate::{self, AgentStatus};
use crate::normalize::Normalizer;
use crate::process::{
    AgentError, AgentPermissionMode, AgentProcess, Command, Pending, StartOpts, context_request,
};
use crate::{AgentAdapter, AgentFuture};

/// Fim do stderr guardado para diagnóstico.
const STDERR_TAIL: usize = 8 * 1024;

/// Claude Code via `claude -p --input-format stream-json --output-format stream-json`.
#[derive(Debug, Clone)]
pub struct ClaudeAdapter {
    /// Executável escolhido; `None` procura a cada uso, para valer uma instalação feita com o
    /// daemon já rodando.
    program: Option<PathBuf>,
    /// Onde a última verificação o achou, quando só o shell de login sabe.
    found: Arc<Mutex<Option<PathBuf>>>,
    host: Option<PathBuf>,
}

impl ClaudeAdapter {
    /// Procura `claude` no PATH (resolve `claude.exe` e `claude.cmd` no Windows).
    pub fn detect() -> Result<Self, AgentError> {
        which::which("claude")
            .map(Self::with_program)
            .map_err(|_| AgentError::NotInstalled)
    }

    /// Usa um executável específico (configuração do usuário e testes).
    pub fn with_program(program: impl Into<PathBuf>) -> Self {
        Self {
            program: Some(program.into()),
            found: Arc::default(),
            host: None,
        }
    }

    /// Sem executável fixo: procura no PATH e nas pastas em que os instaladores o põem.
    pub fn auto() -> Self {
        Self {
            program: None,
            found: Arc::default(),
            host: None,
        }
    }

    fn program(&self) -> Result<PathBuf, AgentError> {
        if let Some(p) = &self.program {
            return Ok(p.clone());
        }
        locate::find_quick()
            .or_else(|| {
                let found = self.found.lock().unwrap_or_else(|e| e.into_inner());
                found.clone().filter(|p| p.is_file())
            })
            .ok_or(AgentError::NotInstalled)
    }

    async fn check(&self) -> AgentStatus {
        let program = match &self.program {
            // um `AIDLE_CLAUDE` que não existe conta como não instalado
            Some(p) => which::which(p).ok(),
            None => match self.program() {
                Ok(p) => Some(p),
                Err(_) => {
                    let found = locate::find_in_login_shell().await;
                    *self.found.lock().unwrap_or_else(|e| e.into_inner()) = found.clone();
                    found
                }
            },
        };
        let Some(program) = program else {
            return AgentStatus::default();
        };
        AgentStatus {
            on_path: locate::on_path(&program, std::env::var_os("PATH").as_deref()),
            logged_in: locate::logged_in(&program).await,
            program: Some(program),
        }
    }

    /// Executável que sabe ser supervisor ([`run_host`](crate::run_host)): com ele, o agente
    /// sobrevive ao reinício do daemon.
    pub fn with_host(mut self, host: impl Into<PathBuf>) -> Self {
        self.host = Some(host.into());
        self
    }

    /// Argumentos da linha de comando. As permissões sempre passam pelo daemon
    /// (`--permission-prompt-tool stdio`), e `--verbose` é obrigatório com `stream-json`.
    pub fn build_args(opts: &StartOpts) -> Result<Vec<String>, AgentError> {
        let mut args: Vec<String> = [
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--permission-prompt-tool",
            "stdio",
            "--permission-mode",
        ]
        .map(String::from)
        .into();
        args.push(
            match opts.permission_mode {
                AgentPermissionMode::Ask => "manual",
                AgentPermissionMode::Plan => "plan",
                AgentPermissionMode::AcceptEdits => "acceptEdits",
                AgentPermissionMode::Auto => "auto",
            }
            .into(),
        );
        if opts.partial_messages {
            args.push("--include-partial-messages".into());
        }
        if let Some(m) = &opts.model {
            args.extend(["--model".into(), safe_arg(m)?]);
        }
        if let Some(e) = &opts.effort {
            args.extend(["--effort".into(), safe_arg(e)?]);
        }
        if let Some(r) = &opts.resume {
            args.extend(["--resume".into(), safe_arg(r)?]);
        }
        if let Some(p) = &opts.system_prompt {
            args.extend(["--append-system-prompt".into(), p.clone()]);
        }
        if !opts.disallowed_tools.is_empty() {
            args.extend(["--disallowedTools".into(), opts.disallowed_tools.join(",")]);
        }
        if let Some(config) = &opts.mcp_config {
            // `--strict`: os servidores MCP do usuário não entram junto
            args.extend([
                "--mcp-config".into(),
                config.clone(),
                "--strict-mcp-config".into(),
            ]);
        }
        if !opts.allowed_tools.is_empty() {
            // por `--settings`, e não `--allowedTools`: uma regra pode ter espaço e vírgula
            let settings = serde_json::json!({"permissions": {"allow": opts.allowed_tools}});
            args.extend(["--settings".into(), settings.to_string()]);
        }
        Ok(args)
    }
}

/// Modelo e id de sessão vão direto para a linha de comando (no Windows, via `.cmd`):
/// só aceitamos caracteres comuns e nunca um valor que pareça outra opção.
fn safe_arg(v: &str) -> Result<String, AgentError> {
    let ok = !v.is_empty()
        && !v.starts_with('-')
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '[' | ']'));
    if ok {
        Ok(v.to_string())
    } else {
        Err(AgentError::InvalidArgument(v.to_string()))
    }
}

impl AgentAdapter for ClaudeAdapter {
    fn id(&self) -> &'static str {
        "claude-code"
    }

    fn status(&self) -> Pin<Box<dyn Future<Output = AgentStatus> + Send + '_>> {
        Box::pin(self.check())
    }

    fn catalog<'a>(
        &'a self,
        cwd: &'a Path,
        partial: mpsc::UnboundedSender<Catalog>,
    ) -> AgentFuture<'a, Catalog> {
        Box::pin(async move { catalog::read(&self.program()?, cwd, partial).await })
    }

    fn add_mcp<'a>(
        &'a self,
        cwd: &'a Path,
        scope: McpScope,
        name: &'a str,
        config: &'a serde_json::Value,
    ) -> AgentFuture<'a, ()> {
        Box::pin(async move { catalog::add_mcp(&self.program()?, cwd, scope, name, config).await })
    }

    fn remove_mcp<'a>(
        &'a self,
        cwd: &'a Path,
        scope: McpScope,
        name: &'a str,
    ) -> AgentFuture<'a, ()> {
        Box::pin(async move { catalog::remove_mcp(&self.program()?, cwd, scope, name).await })
    }

    fn start(&self, opts: StartOpts) -> Result<AgentProcess, AgentError> {
        let args = Self::build_args(&opts)?;
        let program = self.program()?;
        if let (Some(host), Some(dir)) = (&self.host, &opts.spool) {
            let mut env = opts.env.clone();
            let path = std::env::var_os("PATH");
            if let Some(path) = locate::path_with(&program, path.as_deref()) {
                env.push(("PATH".into(), path));
            }
            return crate::spool::start(host, &program, &args, &env, &opts.cwd, dir);
        }
        let mut child = locate::command(&program)
            .args(&args)
            .envs(opts.env.iter().map(|(k, v)| (k, v)))
            .current_dir(&opts.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Sem supervisor, o agente morre junto com o daemon.
            .kill_on_drop(true)
            .spawn()?;

        let mut stdin = child.stdin.take().expect("stdin piped");
        let stdout = child.stdout.take().expect("stdout piped");
        let mut stderr = child.stderr.take().expect("stderr piped");

        let (ev_tx, events) = mpsc::unbounded_channel();
        let (commands, mut cmd_rx) = mpsc::unbounded_channel::<Command>();
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));

        // stdout → eventos normalizados
        let reader = {
            let (tx, pending) = (ev_tx.clone(), pending.clone());
            // fraco, para soltar o handle continuar matando o processo
            let ask = commands.downgrade();
            tokio::spawn(async move {
                let mut normalizer = Normalizer::default();
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    for ev in normalizer.feed(&line) {
                        // no começo do turno: o tamanho da janela, que só viria no fim
                        if matches!(ev, AgentEvent::Started { .. })
                            && let Some(commands) = ask.upgrade()
                        {
                            let _ = commands.send(Command::Line(context_request()));
                        }
                        if let AgentEvent::PermissionRequest {
                            request_id,
                            input,
                            suggestions,
                            ..
                        } = &ev
                        {
                            pending
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .insert(request_id.clone(), (input.clone(), suggestions.clone()));
                        }
                        if tx.send((ev, None)).is_err() {
                            return; // ninguém mais ouve
                        }
                    }
                }
            })
        };

        // stderr → fim do texto, para o `Exited`
        let stderr_task = tokio::spawn(async move {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 2048];
            while let Ok(n) = stderr.read(&mut chunk).await {
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                if buf.len() > 2 * STDERR_TAIL {
                    buf.drain(..buf.len() - STDERR_TAIL);
                }
            }
            let start = buf.len().saturating_sub(STDERR_TAIL);
            String::from_utf8_lossy(&buf[start..]).trim().to_string()
        });

        // dono do processo: escreve no stdin, mata, espera sair
        tokio::spawn(async move {
            let status = loop {
                tokio::select! {
                    cmd = cmd_rx.recv() => match cmd {
                        Some(Command::Line(l)) => {
                            let ok = stdin.write_all(l.as_bytes()).await.is_ok()
                                && stdin.flush().await.is_ok();
                            if !ok {
                                // stdin quebrado: o processo já saiu ou está saindo
                                break child.wait().await.ok();
                            }
                        }
                        // `Kill` explícito, o handle foi solto, ou um `Detach` sem supervisor
                        Some(Command::Kill | Command::Detach) | None => {
                            let _ = child.start_kill();
                            break child.wait().await.ok();
                        }
                    },
                    status = child.wait() => break status.ok(),
                }
            };
            drop(stdin);
            // Garante que `Exited` seja o último evento: espera o stdout esvaziar. O limite evita
            // travar se um processo neto herdou o stdout e o mantém aberto.
            let _ = tokio::time::timeout(Duration::from_secs(2), reader).await;
            let stderr_tail = stderr_task.await.unwrap_or_default();
            let exited = AgentEvent::Exited {
                code: status.and_then(|s| s.code()),
                stderr_tail,
            };
            let _ = ev_tx.send((exited, None));
        });

        Ok(AgentProcess::new(commands, events, pending, None))
    }

    fn attach(&self, spool: &Path, open_requests: &[String]) -> Option<AgentProcess> {
        crate::spool::attach(spool, open_requests)
    }
}
