// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)] // spike descartável: campos de eventos ainda não consumidos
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
    /// O agente pede permissão para usar uma ferramenta (`control_request/can_use_tool`).
    PermissionRequest { request_id: String, tool_name: String, input: Value },
    /// Pedaço de texto em streaming (`--include-partial-messages`).
    TextDelta(String),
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
        ("control_request", _) if v["request"]["subtype"] == "can_use_tool" => {
            out.push(AgentEvent::PermissionRequest {
                request_id: v["request_id"].as_str().unwrap_or_default().into(),
                tool_name: v["request"]["tool_name"].as_str().unwrap_or_default().into(),
                input: v["request"]["input"].clone(),
            })
        }
        ("stream_event", _) => {
            let d = &v["event"]["delta"];
            if d["type"] == "text_delta" {
                out.push(AgentEvent::TextDelta(d["text"].as_str().unwrap_or_default().into()));
            } else {
                out.push(AgentEvent::Ignored);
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

#[derive(Default, Clone, Copy)]
struct Opts<'a> {
    resume: Option<&'a str>,
    /// Permissões roteadas ao daemon (`--permission-prompt-tool stdio`) em vez de `dontAsk`.
    host_permissions: bool,
    /// Streaming de texto token a token.
    partial: bool,
}

impl ClaudeProc {
    fn spawn(cwd: &Path, o: Opts) -> Result<Self> {
        let mut cmd = Command::new("claude");
        cmd.current_dir(cwd)
            .args([
                "-p",
                "--input-format", "stream-json",
                "--output-format", "stream-json",
                "--verbose",
            ])
            .args(if o.host_permissions {
                vec!["--permission-prompt-tool", "stdio", "--permission-mode", "manual"]
            } else {
                vec!["--permission-mode", "dontAsk"]
            })
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            // garante que o filho morre se o daemon cair
            .kill_on_drop(true);
        if o.partial {
            cmd.arg("--include-partial-messages");
        }
        if let Some(id) = o.resume {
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

    async fn respond_permission(&mut self, request_id: &str, allow: bool, input: &Value) -> Result<()> {
        let response = if allow {
            json!({"behavior":"allow","updatedInput":input})
        } else {
            json!({"behavior":"deny","message":"Negado pelo usuário"})
        };
        let msg = json!({"type":"control_response","response":{
            "subtype":"success","request_id":request_id,"response":response}});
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
    let mut p = ClaudeProc::spawn(&dir, Opts::default())?;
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
    let mut cost_t2 = 0.0;
    let cost_t1 = if let AgentEvent::Result { cost_usd, .. } = r1 { cost_usd } else { 0.0 };
    println!("    custo reportado no turno 1: {cost_t1:.4} USD");

    let (a2, r2) = p.run_turn("Qual é o código secreto? Responda só o número.").await?;
    check("turno 2 lembra o contexto (4242)", a2.contains("4242"))?;
    if let AgentEvent::Result { cost_usd, output_tokens, .. } = r2 {
        check("result traz custo e tokens", cost_usd > 0.0 && output_tokens > 0)?;
        println!("    custo reportado no turno 2: {cost_usd:.4} USD, output_tokens={output_tokens}");
        // Se o valor do turno 2 for >= ao do turno 1 e crescer, é acumulado na sessão.
        println!("    acumulado? turno2 > turno1: {}", cost_usd > cost_t1);
        cost_t2 = cost_usd;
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
    let mut p2 = ClaudeProc::spawn(&dir, Opts { resume: Some(&session_id), ..Default::default() })?;
    let (a3, r3) = p2.run_turn("Qual era o código secreto? Responda só o número.").await?;
    check("sessão retomada lembra o código (4242)", a3.contains("4242"))?;
    if let AgentEvent::Result { session_id: sid2, cost_usd: c3, .. } = r3 {
        println!("    custo reportado após resume: {c3:.4} USD (turno 2 do processo anterior: {cost_t2:.4})");
        println!("    session_id após resume: {sid2} (original: {session_id})");
        println!("    mesmo id? {}", sid2 == session_id);
    }
    p2.cancel().await?;

    // ── Cenário 4: permissões roteadas ao daemon ────────────────────────────────────
    for allow in [true, false] {
        println!("\n[4] permissão via control_request ({})", if allow { "permitir" } else { "negar" });
        let wd = std::env::temp_dir().join(format!("aidle-spike-perm-{allow}"));
        let _ = std::fs::remove_dir_all(&wd);
        std::fs::create_dir_all(&wd)?;
        let mut pp = ClaudeProc::spawn(&wd, Opts { host_permissions: true, ..Default::default() })?;
        pp.send("Use a ferramenta Bash para executar exatamente: touch ola.txt . Depois responda: feito.").await?;
        let mut asked = false;
        let mut answer = String::new();
        let t_req = Instant::now();
        loop {
            let ev = timeout(Duration::from_secs(120), pp.events.recv()).await?.context("fim")?;
            match ev {
                AgentEvent::PermissionRequest { request_id, tool_name, input } => {
                    asked = true;
                    println!("    pedido: {tool_name} {input} (após {:?})", t_req.elapsed());
                    pp.respond_permission(&request_id, allow, &input).await?;
                }
                AgentEvent::Text(t) => answer.push_str(&t),
                AgentEvent::Result { .. } => break,
                _ => {}
            }
        }
        let created = wd.join("ola.txt").exists();
        check("daemon recebeu o pedido de permissão", asked)?;
        check(if allow { "arquivo criado após permitir" } else { "arquivo NÃO criado após negar" }, created == allow)?;
        println!("    resposta do agente: {}", answer.lines().next().unwrap_or(""));
        pp.cancel().await?;
    }

    // ── Cenário 5: streaming parcial ────────────────────────────────────────────────
    println!("\n[5] streaming parcial (--include-partial-messages)");
    let mut pq = ClaudeProc::spawn(&dir, Opts { partial: true, ..Default::default() })?;
    pq.send("Conte de 1 a 15, separados por vírgula, sem mais nada.").await?;
    let (mut deltas, mut full) = (0usize, 0usize);
    let mut first_delta: Option<Duration> = None;
    let t_s = Instant::now();
    loop {
        let ev = timeout(Duration::from_secs(120), pq.events.recv()).await?.context("fim")?;
        match ev {
            AgentEvent::TextDelta(_) => {
                deltas += 1;
                first_delta.get_or_insert(t_s.elapsed());
            }
            AgentEvent::Text(_) => full += 1,
            AgentEvent::Result { .. } => break,
            _ => {}
        }
    }
    println!("    deltas={deltas} mensagens completas={full} primeiro delta em {:?}", first_delta);
    check("recebeu deltas de texto antes do fim do turno", deltas > 0)?;
    pq.cancel().await?;

    println!("\nTodos os cenários passaram.");
    Ok(())
}
