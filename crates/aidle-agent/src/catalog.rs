// SPDX-License-Identifier: AGPL-3.0-or-later

//! O que o agente oferece num diretório (comandos, skills, agents e servidores MCP) e a
//! configuração dos servidores MCP, ambos pela própria CLI do Claude Code.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command as Proc;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, timeout};

use crate::event::RateLimits;
use crate::process::AgentError;

/// Tempo máximo da consulta inteira (o `initialize` roda os hooks de início de sessão).
const CATALOG_TIMEOUT: Duration = Duration::from_secs(30);
/// Quanto esperar os servidores MCP saírem de `pending`.
const MCP_WAIT: Duration = Duration::from_secs(8);
const MCP_POLL: Duration = Duration::from_millis(500);
const MCP_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Catalog {
    /// Comandos de barra, inclusive skills e prompts de MCP.
    pub commands: Vec<SlashCommand>,
    pub agents: Vec<Subagent>,
    pub mcp_servers: Vec<McpEntry>,
    /// Limites da conta agora; `None` sem assinatura ou numa CLI que não informa.
    pub limits: Option<RateLimits>,
    /// A conta é uma assinatura do Claude.
    pub subscription: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlashCommand {
    /// Sem a `/`.
    pub name: String,
    pub description: String,
    pub argument_hint: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subagent {
    pub name: String,
    pub description: String,
}

/// Um servidor MCP. A configuração (URL, cabeçalhos, variáveis) fica de fora: pode ter segredos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpEntry {
    pub name: String,
    pub status: String,
    /// `user`, `local`, `project`, `claudeai`, `dynamic`...
    pub scope: String,
    pub tools: u32,
}

/// Onde a configuração de um servidor é gravada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpScope {
    /// Todos os projetos do usuário.
    User,
    /// Só este repositório (vale para todos os worktrees dele), fora do git.
    Local,
}

impl McpScope {
    fn flag(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Local => "local",
        }
    }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn list<T>(v: &Value, item: impl Fn(&Value) -> T) -> Vec<T> {
    v.as_array().into_iter().flatten().map(item).collect()
}

fn commands(v: &Value) -> Vec<SlashCommand> {
    list(v, |c| SlashCommand {
        name: text(&c["name"]),
        description: text(&c["description"]),
        argument_hint: text(&c["argumentHint"]),
    })
    .into_iter()
    // `__nome` é interno; modelo e esforço são escolhidos pela UI, que não veria a troca
    .filter(|c| !c.name.starts_with("__") && !matches!(c.name.as_str(), "" | "model" | "effort"))
    .collect()
}

fn mcp_entries(v: &Value) -> Vec<McpEntry> {
    list(v, |m| McpEntry {
        name: text(&m["name"]),
        status: text(&m["status"]),
        scope: text(&m["scope"]),
        tools: m["tools"].as_array().map_or(0, |t| t.len() as u32),
    })
}

/// Os limites do `get_usage`, que vêm em porcentagem.
fn limits(usage: &Value) -> Option<RateLimits> {
    let used = |k: &str| {
        let window = &usage["rate_limits"][k];
        window["utilization_precise"]
            .as_f64()
            .or(window["utilization"].as_f64())
            .map(|percent| percent / 100.0)
    };
    let limits = RateLimits {
        five_hour: used("five_hour"),
        seven_day: used("seven_day"),
    };
    (limits != RateLimits::default()).then_some(limits)
}

/// Abre um processo só para perguntar. Nenhuma mensagem vai ao modelo, então não gasta tokens.
/// `partial` recebe o que já se sabe enquanto servidores MCP ainda estão conectando: os comandos
/// chegam em décimos de segundo, e os servidores podem levar vários.
pub(crate) async fn read(
    program: &Path,
    cwd: &Path,
    partial: mpsc::UnboundedSender<Catalog>,
) -> Result<Catalog, AgentError> {
    let mut child = Proc::new(program)
        .args([
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--no-session-persistence",
        ])
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let mut stdin = child.stdin.take().expect("stdin piped");
    let mut lines = BufReader::new(child.stdout.take().expect("stdout piped")).lines();

    let request = |id: &str, subtype: &str| {
        format!(
            "{}\n",
            json!({"type": "control_request", "request_id": id, "request": {"subtype": subtype}})
        )
    };
    let ask = async {
        let mut catalog = Catalog::default();
        let mut deadline = Instant::now();
        let (mut usage_done, mut mcp_done) = (false, false);
        stdin
            .write_all(request("init", "initialize").as_bytes())
            .await?;
        while let Some(line) = lines.next_line().await? {
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            // prompts de servidores MCP entram na lista depois que eles conectam
            if v["subtype"] == "commands_changed" {
                catalog.commands = commands(&v["commands"]);
            }
            if v["type"] != "control_response" {
                continue;
            }
            let response = &v["response"];
            let ok = response["subtype"] == "success";
            let body = &response["response"];
            match response["request_id"].as_str().unwrap_or_default() {
                // uma CLI mais antiga não conhece o pedido: o resto continua valendo
                "usage" => {
                    usage_done = true;
                    catalog.limits = limits(body);
                    catalog.subscription = body["subscription_type"].is_string();
                }
                _ if !ok => return Err(AgentError::Command(text(&response["error"]))),
                "init" => {
                    catalog.commands = commands(&body["commands"]);
                    catalog.agents = list(&body["agents"], |a| Subagent {
                        name: text(&a["name"]),
                        description: text(&a["description"]),
                    });
                    deadline = Instant::now() + MCP_WAIT;
                    let both = request("usage", "get_usage") + &request("mcp", "mcp_status");
                    stdin.write_all(both.as_bytes()).await?;
                }
                _ => {
                    catalog.mcp_servers = mcp_entries(&body["mcpServers"]);
                    let pending = catalog.mcp_servers.iter().any(|m| m.status == "pending");
                    mcp_done = !pending || Instant::now() >= deadline;
                    if !mcp_done {
                        if usage_done {
                            let _ = partial.send(catalog.clone());
                        }
                        sleep(MCP_POLL).await;
                        stdin
                            .write_all(request("mcp", "mcp_status").as_bytes())
                            .await?;
                    }
                }
            }
            if usage_done && mcp_done {
                return Ok(catalog);
            }
        }
        Err(AgentError::ProcessGone)
    };
    timeout(CATALOG_TIMEOUT, ask)
        .await
        .map_err(|_| AgentError::Command("Claude Code took too long to answer".into()))?
}

/// O nome vira argumento da CLI: só caracteres comuns, e nunca algo que pareça uma opção.
fn safe_name(name: &str) -> Result<&str, AgentError> {
    let ok = !name.is_empty()
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    if ok {
        Ok(name)
    } else {
        Err(AgentError::InvalidArgument(format!(
            "{name} (use letters, numbers, - and _)"
        )))
    }
}

async fn mcp(program: &Path, cwd: &Path, args: &[&str]) -> Result<(), AgentError> {
    let run = Proc::new(program)
        .arg("mcp")
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let out = timeout(MCP_TIMEOUT, run)
        .await
        .map_err(|_| AgentError::Command("`claude mcp` took too long".into()))??;
    if out.status.success() {
        return Ok(());
    }
    let mut message = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if message.is_empty() {
        message = String::from_utf8_lossy(&out.stdout).trim().to_string();
    }
    Err(AgentError::Command(message))
}

pub(crate) async fn add_mcp(
    program: &Path,
    cwd: &Path,
    scope: McpScope,
    name: &str,
    config: &Value,
) -> Result<(), AgentError> {
    let name = safe_name(name)?;
    let config = config.to_string();
    mcp(
        program,
        cwd,
        &["add-json", "-s", scope.flag(), name, &config],
    )
    .await
}

pub(crate) async fn remove_mcp(
    program: &Path,
    cwd: &Path,
    scope: McpScope,
    name: &str,
) -> Result<(), AgentError> {
    let name = safe_name(name)?;
    mcp(program, cwd, &["remove", "-s", scope.flag(), name]).await
}
