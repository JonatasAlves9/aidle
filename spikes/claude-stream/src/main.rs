//! Spike M1: valida o controle do Claude Code via `--input-format/--output-format stream-json`.
//!
//! Cenários:
//!   1. streaming multi-turno no mesmo processo
//!   2. cancelamento (matar o processo no meio de um turno)
//!   3. retomada de sessão em um processo novo (`--resume <session_id>`)
//!   4. captura de usage/custo no evento `result`

use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::mpsc;
use tokio::time::timeout;

/// Eventos normalizados que o daemon vai gravar em `session_events`.
#[derive(Debug, Clone)]
enum AgentEvent {
    Init { session_id: String, model: String },
    State(String),
    Text(String),
    ToolUse { id: String, name: String, input: Value },
    ToolResult { tool_use_id: String, is_error: bool },
    Result { ok: bool, text: String, cost_usd: f64, output_tokens: u64, session_id: String },
    Ignored,
}

fn normalize(line: &str) -> Result<Vec<AgentEvent>> {
    let v: Value = serde_json::from_str(line).context("linha não é JSON")?;
    let ty = v["type"].as_str().unwrap_or_default();
    let sub = v["subtype"].as_str().unwrap_or_default();
    let mut out = vec![];

    match (ty, sub) {
        ("system", "init") => out.push(AgentEvent::Init {
            session_id: v["session_id"].as_str().unwrap_or_default().into(),
            model: v["model"].as_str().unwrap_or_default().into(),
        }),
        ("system", "session_state_changed") => {
            out.push(AgentEvent::State(v["state"].as_str().unwrap_or_default().into()))
        }
        ("assistant", _) => {
            for block in v["message"]["content"].as_array().into_iter().flatten() {
                match block["type"].as_str() {
                    Some("text") => out.push(AgentEvent::Text(
                        block["text"].as_str().unwrap_or_default().into(),
                    )),
                    Some("tool_use") => out.push(AgentEvent::ToolUse {
                        id: block["id"].as_str().unwrap_or_default().into(),
                        name: block["name"].as_str().unwrap_or_default().into(),
                        input: block["input"].clone(),
                    }),
                    _ => {}
                }
            }
        }
        ("user", _) => {
            for block in v["message"]["content"].as_array().into_iter().flatten() {
                if block["type"] == "tool_result" {
                    out.push(AgentEvent::ToolResult {
                        tool_use_id: block["tool_use_id"].as_str().unwrap_or_default().into(),
                        is_error: block["is_error"].as_bool().unwrap_or(false),
                    });
                }
            }
        }
        ("result", _) => out.push(AgentEvent::Result {
            ok: sub == "success" && !v["is_error"].as_bool().unwrap_or(false),
            text: v["result"].as_str().unwrap_or_default().into(),
            cost_usd: v["total_cost_usd"].as_f64().unwrap_or(0.0),
            output_tokens: v["usage"]["output_tokens"].as_u64().unwrap_or(0),
            session_id: v["session_id"].as_str().unwrap_or_default().into(),
        }),
        _ => out.push(AgentEvent::Ignored),
    }
    Ok(out)
}

/// Um processo `claude` supervisionado.
struct ClaudeProc {
    child: Child,
    stdin: ChildStdin,
    events: mpsc::UnboundedReceiver<AgentEvent>,
}

impl ClaudeProc {
    fn spawn(cwd: &Path, resume: Option<&str>) -> Result<Self> {
        let mut cmd = Command::new("claude");
        cmd.current_dir(cwd)
            .args([
                "-p",
                "--input-format", "stream-json",
                "--output-format", "stream-json",
                "--verbose",
                "--permission-mode", "dontAsk",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            // garante que o filho morre se o daemon cair
            .kill_on_drop(true);
        if let Some(id) = resume {
            cmd.args(["--resume", id]);
        }

        let mut child = cmd.spawn().context("falha ao iniciar `claude`")?;
        let stdin = child.stdin.take().context("sem stdin")?;
        let stdout = child.stdout.take().context("sem stdout")?;

        let (tx, events) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                match normalize(&line) {
                    Ok(evs) => evs.into_iter().for_each(|e| {
                        let _ = tx.send(e);
                    }),
                    Err(e) => eprintln!("[warn] {e}: {line}"),
                }
            }
        });

        Ok(Self { child, stdin, events })
    }

    async fn send(&mut self, text: &str) -> Result<()> {
        let msg = json!({"type":"user","message":{"role":"user","content":text}});
        self.stdin.write_all(format!("{msg}\n").as_bytes()).await?;
        self.stdin.flush().await?;
        Ok(())
    }

    /// Consome eventos até o `result` do turno atual.
    async fn run_turn(&mut self, text: &str) -> Result<(String, AgentEvent)> {
        self.send(text).await?;
        let mut answer = String::new();
        loop {
            let ev = timeout(Duration::from_secs(120), self.events.recv())
                .await
                .context("timeout esperando evento")?
                .context("processo encerrou antes do result")?;
            match &ev {
                AgentEvent::Text(t) => {
                    println!("    texto: {t}");
                    answer.push_str(t);
                }
                AgentEvent::ToolUse { name, .. } => println!("    tool_use: {name}"),
                AgentEvent::Result { .. } => return Ok((answer, ev)),
                _ => {}
            }
        }
    }

    /// Espera o `init` (traz o session_id).
    async fn wait_init(&mut self) -> Result<(String, String)> {
        // O claude em modo stream-json só emite `init` depois da primeira mensagem de usuário.
        loop {
            match timeout(Duration::from_secs(60), self.events.recv()).await? {
                Some(AgentEvent::Init { session_id, model }) => return Ok((session_id, model)),
                Some(_) => continue,
                None => bail!("processo encerrou antes do init"),
            }
        }
    }

    async fn cancel(&mut self) -> Result<std::process::ExitStatus> {
        self.child.start_kill()?;
        Ok(self.child.wait().await?)
    }
}

fn check(name: &str, cond: bool) -> Result<()> {
    println!("  [{}] {name}", if cond { "OK" } else { "FALHOU" });
    if !cond {
        bail!("verificação falhou: {name}");
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let dir = std::env::temp_dir().join("aidle-spike-workdir");
    std::fs::create_dir_all(&dir)?;
    println!("workdir: {}", dir.display());

    // ── Cenário 1: multi-turno no mesmo processo ────────────────────────────────────
    println!("\n[1] multi-turno no mesmo processo");
    let mut p = ClaudeProc::spawn(&dir, None)?;
    let t0 = Instant::now();
    p.send("Memorize: o código secreto é 4242. Responda apenas: ok").await?;
    let (session_id, model) = p.wait_init().await?;
    println!("    session_id={session_id} model={model} (init em {:?})", t0.elapsed());
    // consome o resto do turno 1
    let r1 = loop {
        match timeout(Duration::from_secs(120), p.events.recv()).await?.context("fim")? {
            ev @ AgentEvent::Result { .. } => break ev,
            AgentEvent::Text(t) => println!("    texto: {t}"),
            _ => {}
        }
    };
    check("turno 1 terminou com sucesso", matches!(r1, AgentEvent::Result { ok: true, .. }))?;

    let (a2, r2) = p.run_turn("Qual é o código secreto? Responda só o número.").await?;
    check("turno 2 lembra o contexto (4242)", a2.contains("4242"))?;
    if let AgentEvent::Result { cost_usd, output_tokens, .. } = r2 {
        check("result traz custo e tokens", cost_usd > 0.0 && output_tokens > 0)?;
        println!("    custo={cost_usd:.4} USD, output_tokens={output_tokens}");
    }

    // ── Cenário 2: cancelamento no meio de um turno ─────────────────────────────────
    println!("\n[2] cancelamento no meio de um turno");
    p.send("Escreva uma história longa, com pelo menos 800 palavras, sobre um farol.").await?;
    // espera começar a responder (estado running ou texto) e mata
    let _ = timeout(Duration::from_secs(60), async {
        while let Some(ev) = p.events.recv().await {
            if matches!(ev, AgentEvent::State(ref s) if s == "running") || matches!(ev, AgentEvent::Text(_)) {
                break;
            }
        }
    })
    .await;
    let t_cancel = Instant::now();
    let status = p.cancel().await?;
    println!("    encerrou em {:?} com {status:?}", t_cancel.elapsed());
    check("processo morreu após cancelar", !status.success() || t_cancel.elapsed() < Duration::from_secs(5))?;

    // ── Cenário 3: retomada em processo novo ────────────────────────────────────────
    println!("\n[3] retomada com --resume {session_id}");
    let mut p2 = ClaudeProc::spawn(&dir, Some(&session_id))?;
    let (a3, r3) = p2.run_turn("Qual era o código secreto? Responda só o número.").await?;
    check("sessão retomada lembra o código (4242)", a3.contains("4242"))?;
    if let AgentEvent::Result { session_id: sid2, .. } = r3 {
        println!("    session_id após resume: {sid2} (original: {session_id})");
        println!("    mesmo id? {}", sid2 == session_id);
    }
    p2.cancel().await?;

    println!("\nTodos os cenários passaram.");
    Ok(())
}
