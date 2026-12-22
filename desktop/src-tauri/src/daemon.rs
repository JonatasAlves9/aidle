// SPDX-License-Identifier: AGPL-3.0-or-later

//! Achar o daemon no ar ou subi-lo. Ele roda separado do app: fechar a janela não mata agentes.

use std::fs;
use std::hash::{DefaultHasher, Hasher};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

const DEFAULT_PORT: u16 = 7433;
const WAIT: Duration = Duration::from_secs(15);

#[derive(serde::Serialize)]
pub struct Connection {
    url: String,
    token: String,
    /// O daemon no ar é de uma versão anterior do app e não foi trocado: há agente trabalhando.
    outdated: bool,
}

/// O último daemon que o app subiu: serve para trocá-lo quando o app é atualizado.
#[derive(serde::Serialize, serde::Deserialize)]
struct Started {
    pid: u32,
    build: u64,
}

pub fn ensure() -> Result<Connection, String> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);

    let port = match std::env::var("AIDLE_PORT") {
        Ok(v) => v.parse().map_err(|_| format!("AIDLE_PORT inválida: {v}"))?,
        Err(_) => DEFAULT_PORT,
    };
    let data = match std::env::var_os("AIDLE_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => home()?.join(".aidle"),
    };
    let binary = bundled_daemon()?;
    let build = fingerprint(&binary)?;

    if healthy(port) {
        match outdated(&data, build) {
            // Não interrompe um agente trabalhando: a troca fica para a próxima abertura.
            Some(pid) if !busy(port, &data) => stop(pid, port)?,
            pid => return connection(port, &data, pid.is_some()),
        }
    }
    start(&binary, &data, port, build)?;
    connection(port, &data, false)
}

fn connection(port: u16, data: &Path, outdated: bool) -> Result<Connection, String> {
    Ok(Connection {
        url: format!("http://127.0.0.1:{port}"),
        token: token(data)?,
        outdated,
    })
}

fn token(data: &Path) -> Result<String, String> {
    let path = data.join("token");
    fs::read_to_string(&path)
        .map(|t| t.trim().to_string())
        .map_err(|e| format!("não consegui ler {}: {e}", path.display()))
}

fn home() -> Result<PathBuf, String> {
    std::env::home_dir().ok_or_else(|| "não achei a pasta do usuário".into())
}

/// O `aidle-daemon` que vai dentro do pacote, ao lado do executável do app.
fn bundled_daemon() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let name = format!("aidle-daemon{}", std::env::consts::EXE_SUFFIX);
    Ok(exe.with_file_name(name))
}

fn fingerprint(binary: &Path) -> Result<u64, String> {
    let bytes =
        fs::read(binary).map_err(|e| format!("não consegui ler {}: {e}", binary.display()))?;
    let mut hasher = DefaultHasher::new();
    hasher.write(&bytes);
    Ok(hasher.finish())
}

/// `GET` mínimo em loopback; devolve o corpo se a resposta for 200.
fn get(port: u16, path: &str, token: Option<&str>) -> Option<String> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(500)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    let auth = token
        .map(|t| format!("Authorization: Bearer {t}\r\n"))
        .unwrap_or_default();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{auth}Connection: close\r\n\r\n"
    )
    .ok()?;
    let mut response = String::new();
    stream.read_to_string(&mut response).ok()?;
    let (head, body) = response.split_once("\r\n\r\n")?;
    head.starts_with("HTTP/1.1 200").then(|| body.to_string())
}

fn healthy(port: u16) -> bool {
    get(port, "/health", None).is_some_and(|body| body.contains("\"version\""))
}

/// Há agente trabalhando ou esperando resposta? Na dúvida, sim.
fn busy(port: u16, data: &Path) -> bool {
    let snapshot = token(data)
        .ok()
        .and_then(|t| get(port, "/snapshot", Some(&t)))
        .and_then(|body| serde_json::from_str::<serde_json::Value>(&body).ok());
    let Some(sessions) = snapshot.as_ref().and_then(|s| s["sessions"].as_array()) else {
        return true;
    };
    sessions
        .iter()
        .any(|s| matches!(s["state"].as_str(), Some("running" | "waiting_for_user")))
}

/// O PID do daemon que o app subiu, se ele ainda roda e é de outra versão do app.
fn outdated(data: &Path, build: u64) -> Option<u32> {
    let text = fs::read_to_string(data.join("daemon.json")).ok()?;
    let started: Started = serde_json::from_str(&text).ok()?;
    (started.build != build && is_daemon(started.pid)).then_some(started.pid)
}

fn is_daemon(pid: u32) -> bool {
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("tasklist");
        c.args(["/FI", &format!("PID eq {pid}")]);
        c
    } else {
        let mut c = Command::new("ps");
        c.args(["-p", &pid.to_string(), "-o", "comm="]);
        c
    };
    cmd.output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("aidle-daemon"))
}

fn stop(pid: u32, port: u16) -> Result<(), String> {
    // Em Unix é um SIGTERM: o daemon encerra agentes e terminais antes de sair.
    let status = if cfg!(windows) {
        Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .status()
    } else {
        Command::new("kill").arg(pid.to_string()).status()
    };
    status.map_err(|e| e.to_string())?;
    let deadline = Instant::now() + WAIT;
    while healthy(port) {
        if Instant::now() > deadline {
            return Err("o daemon antigo não encerrou".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn start(binary: &Path, data: &Path, port: u16, build: u64) -> Result<(), String> {
    fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let log_path = data.join("daemon.log");
    let big = fs::metadata(&log_path).is_ok_and(|m| m.len() > 5_000_000);
    let log = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(!big)
        .truncate(big)
        .open(&log_path)
        .map_err(|e| e.to_string())?;

    let mut cmd = Command::new(binary);
    cmd.current_dir(home()?)
        .env("PATH", login_path())
        .env("AIDLE_PORT", port.to_string())
        .stdin(Stdio::null())
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log);
    // Um app aberto pelo Finder não tem locale, e os terminais precisam de UTF-8.
    if std::env::var_os("LANG").is_none() {
        cmd.env("LANG", "en_US.UTF-8");
    }
    detach(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("não consegui executar {}: {e}", binary.display()))?;

    let deadline = Instant::now() + WAIT;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!(
                "o daemon saiu ({status}). Veja {}\n{}",
                log_path.display(),
                tail(&log_path)
            ));
        }
        if healthy(port) {
            break;
        }
        if Instant::now() > deadline {
            return Err(format!(
                "o daemon não respondeu. Veja {}",
                log_path.display()
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let started = Started {
        pid: child.id(),
        build,
    };
    if let Ok(text) = serde_json::to_string(&started) {
        let _ = fs::write(data.join("daemon.json"), text);
    }
    // Recolhe o processo se ele sair com o app aberto.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Fora do grupo de processos do app, para continuar depois que ele fecha.
fn detach(cmd: &mut Command) {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(cmd, 0);
    #[cfg(windows)]
    {
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        std::os::windows::process::CommandExt::creation_flags(cmd, 0x0000_0008 | 0x0000_0200);
    }
}

fn tail(path: &Path) -> String {
    let text = fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(8)..].join("\n")
}

/// Um app aberto pelo Finder herda um PATH mínimo, sem `claude` nem `gh`: pega o do shell.
fn login_path() -> String {
    let current = std::env::var("PATH").unwrap_or_default();
    if cfg!(windows) {
        return current;
    }
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let output = Command::new(shell)
            .args(["-ilc", "printf '\\n__PATH__%s\\n' \"$PATH\""])
            .stdin(Stdio::null())
            .output();
        let _ = send.send(output);
    });
    receive
        .recv_timeout(Duration::from_secs(5))
        .ok()
        .and_then(Result::ok)
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .find_map(|l| l.strip_prefix("__PATH__").map(str::to_string))
        })
        .unwrap_or(current)
}
