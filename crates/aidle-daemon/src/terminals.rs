// SPDX-License-Identifier: AGPL-3.0-or-later

//! Terminais de um workspace: um PTY de verdade por terminal, no worktree.
//!
//! Há três tipos: `shell` (o shell do usuário), `setup` e `run` (o script do repositório). Eles
//! vivem na memória do daemon: reiniciar o daemon encerra todos. Cada um guarda o fim da saída
//! para quem se conectar depois.

use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aidle_store::Workspace;
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use tokio::sync::broadcast;

use crate::core::Core;
use crate::error::{CoreError, Result};

/// Fim da saída guardado por terminal.
const SCROLLBACK: usize = 200 * 1024;
const MAX_PER_WORKSPACE: usize = 12;
/// Tempo para um script atender ao Ctrl+C antes de ser morto.
const STOP_GRACE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalKind {
    Shell,
    Setup,
    Run,
    /// Um dos scripts com nome do repositório.
    Script,
}

impl TerminalKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shell => "shell",
            Self::Setup => "setup",
            Self::Run => "run",
            Self::Script => "script",
        }
    }
}

#[derive(Debug, Clone)]
pub enum TerminalEvent {
    Output(Arc<[u8]>),
    /// `None` se o código não pôde ser lido.
    Exit(Option<u32>),
}

#[derive(Debug, Default)]
struct Screen {
    scrollback: VecDeque<u8>,
    exit: Option<Option<u32>>,
}

/// O que as threads do PTY compartilham. Separado do [`Terminal`] para que soltar o terminal
/// feche o PTY mesmo com as threads ainda lendo.
#[derive(Debug)]
struct Shared {
    screen: Mutex<Screen>,
    events: broadcast::Sender<TerminalEvent>,
}

impl Shared {
    fn screen(&self) -> std::sync::MutexGuard<'_, Screen> {
        self.screen.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn push(&self, data: &[u8]) {
        // Guarda e anuncia sob o mesmo lock: quem se conecta não perde nem repete nada.
        let mut screen = self.screen();
        screen.scrollback.extend(data);
        let excess = screen.scrollback.len().saturating_sub(SCROLLBACK);
        screen.scrollback.drain(..excess);
        let _ = self.events.send(TerminalEvent::Output(data.into()));
    }
}

pub struct Terminal {
    pub id: String,
    pub workspace_id: String,
    pub kind: TerminalKind,
    /// O nome do script, em `Script`.
    pub name: Option<String>,
    shared: Arc<Shared>,
    input: Sender<Vec<u8>>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    /// Só o Unix usa: lá o `kill` derruba o grupo de processos inteiro.
    #[cfg_attr(not(unix), allow(dead_code))]
    pid: Option<u32>,
}

impl Terminal {
    /// `None` enquanto roda; senão o código de saída (se conhecido).
    pub fn exit(&self) -> Option<Option<u32>> {
        self.shared.screen().exit
    }

    /// A saída guardada, o estado e os próximos eventos, sem buraco entre eles.
    pub fn attach(
        &self,
    ) -> (
        Vec<u8>,
        Option<Option<u32>>,
        broadcast::Receiver<TerminalEvent>,
    ) {
        let screen = self.shared.screen();
        let (a, b) = screen.scrollback.as_slices();
        ([a, b].concat(), screen.exit, self.shared.events.subscribe())
    }

    pub fn write(&self, data: Vec<u8>) {
        // a thread de escrita sumiu: o processo já saiu
        let _ = self.input.send(data);
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let master = self.master.lock().unwrap_or_else(|e| e.into_inner());
        let _ = master.resize(size(cols, rows));
    }

    /// Mata o processo (e, em Unix, o grupo dele: um `npm run dev` tem filhos).
    pub fn kill(&self) {
        if self.exit().is_some() {
            return;
        }
        #[cfg(unix)]
        if let Some(pid) = self.pid {
            let _ = std::process::Command::new("kill")
                .args(["-KILL", "--", &format!("-{pid}")])
                .stderr(std::process::Stdio::null())
                .status();
        }
        let _ = self.killer.lock().unwrap_or_else(|e| e.into_inner()).kill();
    }
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols: cols.clamp(2, 500),
        rows: rows.clamp(2, 300),
        pixel_width: 0,
        pixel_height: 0,
    }
}

/// Sem script, o shell do usuário como login shell (para carregar o PATH e o prompt dele).
fn command(script: Option<&str>) -> CommandBuilder {
    if cfg!(windows) {
        let mut cmd = CommandBuilder::new("powershell");
        if let Some(script) = script {
            cmd.args(["-NoProfile", "-Command", script]);
        }
        return cmd;
    }
    match script {
        Some(script) => {
            let mut cmd = CommandBuilder::new("sh");
            cmd.args(["-c", script]);
            cmd
        }
        None => {
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
            let mut cmd = CommandBuilder::new(shell);
            cmd.arg("-l");
            cmd
        }
    }
}

struct Spawn<'a> {
    workspace_id: &'a str,
    kind: TerminalKind,
    name: Option<String>,
    cwd: &'a Path,
    env: Vec<(String, String)>,
    script: Option<&'a str>,
    cols: u16,
    rows: u16,
}

fn spawn(req: Spawn<'_>) -> anyhow::Result<Terminal> {
    let pty = native_pty_system().openpty(size(req.cols, req.rows))?;
    let mut cmd = command(req.script);
    cmd.cwd(req.cwd);
    for (key, value) in req.env {
        cmd.env(key, value);
    }
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");

    let mut child = pty.slave.spawn_command(cmd)?;
    drop(pty.slave);
    let mut reader = pty.master.try_clone_reader()?;
    let mut writer = pty.master.take_writer()?;
    let killer = child.clone_killer();
    let pid = child.process_id();

    let shared = Arc::new(Shared {
        screen: Mutex::default(),
        events: broadcast::channel(1024).0,
    });
    let (input, keys): (Sender<Vec<u8>>, Receiver<Vec<u8>>) = channel();
    std::thread::spawn(move || {
        for data in keys {
            if writer
                .write_all(&data)
                .and_then(|()| writer.flush())
                .is_err()
            {
                break;
            }
        }
    });

    let (done, drained) = channel::<()>();
    let output = shared.clone();
    std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        // Em Unix a leitura dá erro (EIO) quando o último processo fecha o terminal.
        while let Ok(n) = reader.read(&mut chunk) {
            if n == 0 {
                break;
            }
            output.push(&chunk[..n]);
        }
        let _ = done.send(());
    });
    let ended = shared.clone();
    std::thread::spawn(move || {
        let code = child.wait().ok().map(|s| s.exit_code());
        // Deixa a saída esvaziar antes de anunciar o fim. O limite cobre o Windows, onde a
        // leitura não termina sozinha, e filhos que seguem com o terminal aberto.
        let _ = drained.recv_timeout(Duration::from_millis(500));
        let mut screen = ended.screen();
        screen.exit = Some(code);
        let _ = ended.events.send(TerminalEvent::Exit(code));
    });

    Ok(Terminal {
        id: uuid::Uuid::now_v7().to_string(),
        workspace_id: req.workspace_id.into(),
        kind: req.kind,
        name: req.name,
        shared,
        input,
        master: Mutex::new(pty.master),
        killer: Mutex::new(killer),
        pid,
    })
}

#[derive(Default)]
pub struct Terminals(Mutex<HashMap<String, Arc<Terminal>>>);

impl Terminals {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<Terminal>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Mais antigos primeiro (UUID v7 ordena por tempo).
    fn of(&self, workspace_id: &str) -> Vec<Arc<Terminal>> {
        let mut list: Vec<_> = self
            .map()
            .values()
            .filter(|t| t.workspace_id == workspace_id)
            .cloned()
            .collect();
        list.sort_by(|a, b| a.id.cmp(&b.id));
        list
    }
}

pub struct NewTerminalRequest {
    pub workspace_id: String,
    pub kind: TerminalKind,
    /// Só para `Script`: qual deles.
    pub name: Option<String>,
    pub cols: u16,
    pub rows: u16,
}

impl Core {
    pub fn list_terminals(&self, workspace_id: &str) -> Vec<Arc<Terminal>> {
        self.terminals.of(workspace_id)
    }

    pub fn terminal(&self, id: &str) -> Result<Arc<Terminal>> {
        self.terminals
            .map()
            .get(id)
            .cloned()
            .ok_or_else(|| CoreError::NotFound(format!("terminal not found: {id}")))
    }

    /// Abre um terminal no worktree. `setup` e `run` têm um só por workspace: o anterior é
    /// encerrado e substituído.
    pub async fn create_terminal(&self, req: NewTerminalRequest) -> Result<Arc<Terminal>> {
        let (ws, path) = self.workspace_tree(&req.workspace_id).await?;
        let repo_id = ws.repository_id.clone();
        let repo = self.db(move |s| s.get_repository(&repo_id)).await?;
        // Um shell não executa nada do repositório, então não depende do `aidle.json`.
        let repo = match req.kind {
            TerminalKind::Shell => repo,
            _ => self.runnable_repository(repo, &path).await?,
        };
        // O que vai rodar, com o nome para a mensagem de erro e para a aba.
        let (label, script, name) = match req.kind {
            TerminalKind::Shell => (String::new(), None, None),
            TerminalKind::Setup => ("setup script".into(), repo.setup_script.clone(), None),
            TerminalKind::Run => ("run script".into(), repo.run_script.clone(), None),
            TerminalKind::Script => {
                let asked = req.name.as_deref().map(str::trim).unwrap_or_default();
                if asked.is_empty() {
                    return Err(CoreError::Invalid("a script needs a name".into()));
                }
                let found = repo
                    .named_scripts
                    .iter()
                    .find(|s| s.name.to_lowercase() == asked.to_lowercase());
                (
                    format!("script named \"{asked}\""),
                    found.map(|s| s.command.clone()),
                    found.map(|s| s.name.clone()),
                )
            }
        };
        let script =
            match req.kind {
                TerminalKind::Shell => None,
                _ => Some(script.filter(|s| !s.trim().is_empty()).ok_or_else(|| {
                    CoreError::Conflict(format!("this repository has no {label}"))
                })?),
            };

        if req.kind != TerminalKind::Shell {
            for old in self.terminals.of(&ws.id) {
                if old.kind == req.kind && old.name == name {
                    self.remove_terminal(&old.id);
                }
            }
        }
        if self.terminals.of(&ws.id).len() >= MAX_PER_WORKSPACE {
            return Err(CoreError::Conflict(
                "too many terminals in this workspace; close one first".into(),
            ));
        }

        let env = self.script_env(&ws, &PathBuf::from(&repo.path));
        let terminal = spawn(Spawn {
            workspace_id: &ws.id,
            kind: req.kind,
            name,
            cwd: &path,
            env,
            script: script.as_deref(),
            cols: req.cols,
            rows: req.rows,
        })
        .map_err(|e| CoreError::Internal(format!("could not open a terminal: {e}")))?;
        let terminal = Arc::new(terminal);
        self.terminals
            .map()
            .insert(terminal.id.clone(), terminal.clone());
        Ok(terminal)
    }

    /// Ctrl+C, como no terminal; quem ignorar é morto depois de um tempo. A saída fica.
    pub fn stop_terminal(&self, id: &str) -> Result<()> {
        let terminal = self.terminal(id)?;
        terminal.write(vec![0x03]);
        tokio::spawn(async move {
            tokio::time::sleep(STOP_GRACE).await;
            terminal.kill();
        });
        Ok(())
    }

    /// Encerra e esquece. Idempotente.
    pub fn remove_terminal(&self, id: &str) {
        if let Some(t) = self.terminals.map().remove(id) {
            t.kill();
        }
    }

    pub(crate) fn remove_workspace_terminals(&self, workspace_id: &str) {
        for t in self.terminals.of(workspace_id) {
            self.remove_terminal(&t.id);
        }
    }

    pub fn shutdown_terminals(&self) {
        let all: Vec<_> = self.terminals.map().drain().map(|(_, t)| t).collect();
        for t in all {
            t.kill();
        }
    }

    fn setup_log_path(&self, workspace_id: &str) -> PathBuf {
        self.config
            .data_dir
            .join("setup-logs")
            .join(format!("{workspace_id}.log"))
    }

    /// Guarda a saída do setup rodado na criação. Falhar aqui não atrapalha o workspace.
    pub(crate) fn save_setup_log(&self, ws: &Workspace, output: &str) {
        let path = self.setup_log_path(&ws.id);
        let saved = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, output));
        if let Err(e) = saved {
            tracing::warn!("não guardei o log do setup: {e}");
        }
    }

    pub async fn setup_log(&self, workspace_id: &str) -> Result<Option<String>> {
        let ws = self.get_workspace(workspace_id).await?;
        Ok(std::fs::read_to_string(self.setup_log_path(&ws.id)).ok())
    }
}
