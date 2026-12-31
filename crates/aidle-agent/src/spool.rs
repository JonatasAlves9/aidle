// SPDX-License-Identifier: AGPL-3.0-or-later

//! Agente sob um supervisor, para sobreviver ao reinício do daemon (ADR 0008).
//!
//! O supervisor é um processo à parte, dono do `claude`. Os dois lados conversam por arquivos
//! numa pasta por sessão, que funcionam igual nos três SOs:
//!
//! | Arquivo     | Quem escreve | Conteúdo                                      |
//! |-------------|--------------|-----------------------------------------------|
//! | `in.jsonl`  | daemon       | linhas para o stdin do agente, e o pedido de parar |
//! | `out.jsonl` | agente       | o stdout                                      |
//! | `err.log`   | agente       | o stderr                                      |
//! | `consumed`  | daemon       | até que byte de `out.jsonl` já foi gravado    |
//! | `lock`      | supervisor   | travado enquanto ele vive                     |
//! | `exit.json` | supervisor   | o código de saída do agente                   |

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command as Proc, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::event::AgentEvent;
use crate::normalize::Normalizer;
use crate::process::{AgentError, AgentProcess, Command, Emitted, Pending, context_request};

/// Primeiro argumento que põe um executável no papel de supervisor.
pub const HOST_ARG: &str = "__agent-host";

const POLL: Duration = Duration::from_millis(30);
/// Quanto esperar o supervisor obedecer ao pedido de parar.
const KILL_GRACE: Duration = Duration::from_secs(5);
const STDERR_TAIL: usize = 8 * 1024;
const KILL_LINE: &str = "{\"aidle\":\"kill\"}\n";

// ── supervisor ──────────────────────────────────────────────────────────────────────────

/// O processo supervisor: `<exe> __agent-host <pasta> <programa> <args…>`. Roda o agente no
/// diretório atual e volta com o código de saída do próprio supervisor.
pub fn run_host(args: impl IntoIterator<Item = OsString>) -> i32 {
    let mut args = args.into_iter();
    let (Some(dir), Some(program)) = (args.next(), args.next()) else {
        return 64;
    };
    let dir = PathBuf::from(dir);
    match host(&dir, program, args.collect()) {
        Ok(()) => 0,
        Err(e) => {
            let _ = append(&dir.join("err.log"), &format!("agent host: {e}\n"));
            let _ = write_atomic(&dir.join("exit.json"), &json!({"code": null}).to_string());
            1
        }
    }
}

fn host(dir: &Path, program: OsString, args: Vec<OsString>) -> std::io::Result<()> {
    let lock = open_lock(dir)?;
    lock.lock()?;
    let mut child = Proc::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(File::create(dir.join("out.jsonl"))?)
        .stderr(File::create(dir.join("err.log"))?)
        .spawn()?;
    let mut stdin = child.stdin.take();
    let input = dir.join("in.jsonl");
    let mut offset = 0;
    let status = loop {
        for line in read_lines(&input, &mut offset) {
            if line == KILL_LINE.as_bytes() {
                let _ = child.kill();
            } else if let Some(pipe) = &mut stdin
                && pipe.write_all(&line).and_then(|()| pipe.flush()).is_err()
            {
                stdin = None;
            }
        }
        if let Some(status) = child.try_wait()? {
            break status;
        }
        // A pasta sumiu (dados apagados): não há mais quem converse com o agente.
        if !input.exists() {
            let _ = child.kill();
        }
        std::thread::sleep(POLL);
    };
    write_atomic(
        &dir.join("exit.json"),
        &json!({"code": status.code()}).to_string(),
    )
}

// ── lado do daemon ──────────────────────────────────────────────────────────────────────

/// Sobe o supervisor numa pasta nova e devolve o handle do agente.
pub(crate) fn start(
    host: &Path,
    program: &Path,
    args: &[String],
    env: &[(String, String)],
    cwd: &Path,
    dir: &Path,
) -> Result<AgentProcess, AgentError> {
    let _ = fs::remove_dir_all(dir);
    create_private_dir(dir)?;
    File::create(dir.join("in.jsonl"))?;
    let mut cmd = Proc::new(host);
    cmd.arg(HOST_ARG)
        .arg(dir)
        .arg(program)
        .args(args)
        // o supervisor repassa o ambiente ao agente
        .envs(env.iter().map(|(k, v)| (k, v)))
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach(&mut cmd);
    let child = cmd.spawn()?;
    Ok(watch(dir, Some(child), 0, HashMap::new()))
}

/// Reata com um supervisor deixado por um daemon anterior, vivo ou não. `open_requests` são os
/// pedidos de permissão que continuam sem resposta.
pub(crate) fn attach(dir: &Path, open_requests: &[String]) -> Option<AgentProcess> {
    if !dir.join("lock").exists() {
        return None;
    }
    let consumed = fs::read_to_string(dir.join("consumed"))
        .ok()
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or(0);
    let open = open_requests
        .iter()
        .map(|id| (id.clone(), (Value::Null, vec![])))
        .collect();
    Some(watch(dir, None, consumed, open))
}

/// `open` chega só com os ids: o conteúdo de cada pedido é relido da saída do agente.
fn watch(
    dir: &Path,
    mut child: Option<Child>,
    consumed: u64,
    open: HashMap<String, (Value, Vec<Value>)>,
) -> AgentProcess {
    let (ev_tx, events) = mpsc::unbounded_channel::<Emitted>();
    let (commands, mut cmd_rx) = mpsc::unbounded_channel::<Command>();
    let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
    let dir = dir.to_path_buf();
    let cursor = dir.join("consumed");
    let mut reader = Reader {
        input: dir.join("in.jsonl"),
        output: dir.join("out.jsonl"),
        normalizer: Normalizer::default(),
        offset: 0,
        consumed,
        open,
        pending: pending.clone(),
        events: ev_tx.clone(),
    };
    // Antes de devolver o handle: quem reata já pode responder a um pedido pendente.
    reader.pump();

    tokio::spawn(async move {
        let input = dir.join("in.jsonl");
        let mut killed_at: Option<Instant> = None;
        let mut closed = false;
        let code = loop {
            tokio::select! {
                biased;
                cmd = cmd_rx.recv(), if !closed => {
                    let line = match cmd {
                        Some(Command::Line(l)) => l,
                        // o daemon vai sair e o agente continua
                        Some(Command::Detach) => return,
                        // `Kill` explícito, ou o handle foi solto
                        other => {
                            closed = other.is_none();
                            killed_at.get_or_insert_with(Instant::now);
                            KILL_LINE.into()
                        }
                    };
                    if let Err(e) = append(&input, &line) {
                        killed_at.get_or_insert_with(Instant::now);
                        let _ = append(&dir.join("err.log"), &format!("agent input: {e}\n"));
                    }
                    continue;
                }
                () = tokio::time::sleep(POLL) => {}
            }
            // Conferido antes de ler: depois de sair, nada mais é escrito, então a leitura
            // abaixo pega o fim da saída.
            let exit = host_exit(&dir, &mut child);
            reader.pump();
            if let Some(code) = exit {
                break code;
            }
            if killed_at.is_some_and(|t| t.elapsed() > KILL_GRACE) {
                // supervisor travado: morto ele, o agente perde o stdin e sai
                if let Some(c) = &mut child {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                break None;
            }
        };
        let stderr_tail = tail(&dir.join("err.log"));
        let _ = fs::remove_dir_all(&dir);
        let _ = ev_tx.send((AgentEvent::Exited { code, stderr_tail }, None));
    });

    AgentProcess::new(commands, events, pending, Some(cursor))
}

/// Transforma a saída do agente em eventos, uma vez cada linha.
struct Reader {
    input: PathBuf,
    output: PathBuf,
    normalizer: Normalizer,
    offset: u64,
    consumed: u64,
    open: HashMap<String, (Value, Vec<Value>)>,
    pending: Pending,
    events: mpsc::UnboundedSender<Emitted>,
}

impl Reader {
    fn pump(&mut self) {
        let mut position = self.offset;
        for line in read_lines(&self.output, &mut self.offset) {
            position += line.len() as u64;
            // o que o daemon anterior já gravou só serve para reconstruir o estado
            let seen = position <= self.consumed;
            let mut events = self.normalizer.feed(&String::from_utf8_lossy(&line));
            for ev in &events {
                if let AgentEvent::PermissionRequest {
                    request_id,
                    input,
                    suggestions,
                    ..
                } = ev
                    && (!seen || self.open.contains_key(request_id))
                {
                    self.pending
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(request_id.clone(), (input.clone(), suggestions.clone()));
                }
            }
            if seen {
                continue;
            }
            // no começo do turno: o tamanho da janela
            if events
                .iter()
                .any(|e| matches!(e, AgentEvent::Started { .. }))
            {
                let _ = append(&self.input, &context_request());
            }
            let last = events.pop();
            for ev in events {
                let _ = self.events.send((ev, None));
            }
            if let Some(ev) = last {
                let _ = self.events.send((ev, Some(position)));
            }
        }
    }
}

/// `Some(código)` se o supervisor terminou.
fn host_exit(dir: &Path, child: &mut Option<Child>) -> Option<Option<i32>> {
    let recorded = || {
        let text = fs::read_to_string(dir.join("exit.json")).ok()?;
        let v: Value = serde_json::from_str(&text).ok()?;
        Some(v["code"].as_i64().and_then(|c| i32::try_from(c).ok()))
    };
    if let Some(code) = recorded() {
        // recolhe o processo, para não deixar um zumbi
        if let Some(c) = child {
            let _ = c.try_wait();
        }
        return Some(code);
    }
    let gone = match child {
        // recém-criado: pode ainda não ter travado o arquivo, então vale o processo
        Some(c) => !matches!(c.try_wait(), Ok(None)),
        None => open_lock(dir).map_or(true, |f| f.try_lock().is_ok()),
    };
    // terminou entre a primeira leitura e a conferência
    gone.then(|| recorded().flatten())
}

// ── arquivos ────────────────────────────────────────────────────────────────────────────

fn open_lock(dir: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("lock"))
}

/// A conversa passa por aqui: só o dono lê.
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

/// Fora do grupo de processos do daemon, para um Ctrl+C ou o fim dele não levarem junto.
fn detach(cmd: &mut Proc) {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(cmd, 0);
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
        std::os::windows::process::CommandExt::creation_flags(cmd, 0x0800_0000 | 0x0000_0200);
    }
}

fn append(path: &Path, text: &str) -> std::io::Result<()> {
    OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)?
        .write_all(text.as_bytes())
}

pub(crate) fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text)?;
    fs::rename(tmp, path)
}

/// As linhas completas escritas desde `offset`, que avança até o fim da última.
fn read_lines(path: &Path, offset: &mut u64) -> Vec<Vec<u8>> {
    let mut buf = Vec::new();
    let read = File::open(path).and_then(|mut f| {
        f.seek(SeekFrom::Start(*offset))?;
        f.read_to_end(&mut buf)
    });
    if read.is_err() {
        return vec![];
    }
    let lines: Vec<Vec<u8>> = buf
        .split_inclusive(|b| *b == b'\n')
        .filter(|l| l.ends_with(b"\n"))
        .map(<[u8]>::to_vec)
        .collect();
    *offset += lines.iter().map(|l| l.len() as u64).sum::<u64>();
    lines
}

fn tail(path: &Path) -> String {
    let bytes = fs::read(path).unwrap_or_default();
    let start = bytes.len().saturating_sub(STDERR_TAIL);
    String::from_utf8_lossy(&bytes[start..]).trim().to_string()
}
