// SPDX-License-Identifier: AGPL-3.0-or-later

//! O que o campo de mensagem oferece num workspace (comandos, skills, agents) e os servidores
//! MCP do Claude Code. Quem sabe tudo isso é a CLI; o daemon só pergunta e guarda por um tempo.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use aidle_agent::{Catalog, McpScope, RateLimits};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};
use ts_rs::TS;

use crate::core::Core;
use crate::error::{CoreError, Result};

/// Consultar abre um processo do agente: vale por este tempo, salvo pedido de atualização.
const FRESH: Duration = Duration::from_secs(60);

/// A última versão de uma consulta; `None` até a primeira chegar.
type Answer = Option<std::result::Result<(Catalog, bool), String>>;

/// Uma consulta por worktree, em andamento ou pronta: pedidos simultâneos esperam a mesma.
pub(crate) type Catalogs = std::sync::Mutex<HashMap<PathBuf, (Instant, watch::Receiver<Answer>)>>;

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CatalogDto {
    pub commands: Vec<SlashCommandDto>,
    pub agents: Vec<SubagentDto>,
    pub mcp_servers: Vec<McpEntryDto>,
    pub limits: Option<LimitsDto>,
    pub subscription: bool,
    /// `false` enquanto servidores MCP ainda conectam: vale perguntar de novo em instantes.
    pub complete: bool,
}

/// Uso das janelas de limite da conta, de 0 a 1.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LimitsDto {
    pub five_hour: Option<f64>,
    pub seven_day: Option<f64>,
}

impl From<RateLimits> for LimitsDto {
    fn from(l: RateLimits) -> Self {
        Self {
            five_hour: l.five_hour,
            seven_day: l.seven_day,
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SlashCommandDto {
    pub name: String,
    pub description: String,
    pub argument_hint: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SubagentDto {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct McpEntryDto {
    pub name: String,
    pub status: String,
    /// Só `user` e `local` podem ser removidos por aqui.
    pub scope: String,
    pub tools: u32,
}

impl CatalogDto {
    fn new(c: Catalog, complete: bool) -> Self {
        Self {
            complete,
            limits: c.limits.map(Into::into),
            subscription: c.subscription,
            commands: c
                .commands
                .into_iter()
                .map(|c| SlashCommandDto {
                    name: c.name,
                    description: c.description,
                    argument_hint: c.argument_hint,
                })
                .collect(),
            agents: c
                .agents
                .into_iter()
                .map(|a| SubagentDto {
                    name: a.name,
                    description: a.description,
                })
                .collect(),
            mcp_servers: c
                .mcp_servers
                .into_iter()
                .map(|m| McpEntryDto {
                    name: m.name,
                    status: m.status,
                    scope: m.scope,
                    tools: m.tools,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum McpScopeDto {
    User,
    Local,
}

impl From<McpScopeDto> for McpScope {
    fn from(s: McpScopeDto) -> Self {
        match s {
            McpScopeDto::User => McpScope::User,
            McpScopeDto::Local => McpScope::Local,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum McpTransportDto {
    Http,
    Sse,
    Stdio,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct McpServerBody {
    pub name: String,
    pub scope: McpScopeDto,
    pub transport: McpTransportDto,
    /// `http` e `sse`.
    #[serde(default)]
    #[ts(optional)]
    pub url: Option<String>,
    /// `stdio`: o programa, sem os argumentos.
    #[serde(default)]
    #[ts(optional)]
    pub command: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub args: Option<Vec<String>>,
    /// Cabeçalhos (`http`, `sse`) ou variáveis de ambiente (`stdio`).
    #[serde(default)]
    #[ts(optional)]
    pub values: Option<BTreeMap<String, String>>,
}

/// O JSON que `claude mcp add-json` espera.
fn config(body: &McpServerBody) -> Result<Value> {
    let filled = |v: &Option<String>, what: &str| {
        v.as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .ok_or_else(|| CoreError::Invalid(format!("the {what} is required")))
    };
    let values = body.values.clone().unwrap_or_default();
    Ok(match body.transport {
        McpTransportDto::Stdio => json!({
            "type": "stdio",
            "command": filled(&body.command, "command")?,
            "args": body.args.clone().unwrap_or_default(),
            "env": values,
        }),
        remote => json!({
            "type": if matches!(remote, McpTransportDto::Sse) { "sse" } else { "http" },
            "url": filled(&body.url, "URL")?,
            "headers": values,
        }),
    })
}

impl Core {
    /// A pasta do worktree, que precisa existir.
    async fn agent_dir(&self, workspace_id: &str) -> Result<PathBuf> {
        let path = PathBuf::from(self.get_workspace(workspace_id).await?.path);
        if !path.is_dir() {
            return Err(CoreError::Conflict("the workspace is not ready".into()));
        }
        Ok(path)
    }

    /// Responde com a primeira versão que houver; a consulta segue até os servidores conectarem.
    pub async fn workspace_catalog(&self, workspace_id: &str, refresh: bool) -> Result<CatalogDto> {
        let dir = self.agent_dir(workspace_id).await?;
        let mut answer = self.catalog_query(dir, refresh);
        let answer = answer
            .wait_for(Option::is_some)
            .await
            .map_err(|_| CoreError::Internal("the catalog query stopped".into()))?
            .clone();
        match answer {
            Some(Ok((catalog, complete))) => Ok(CatalogDto::new(catalog, complete)),
            Some(Err(message)) => Err(CoreError::Invalid(message)),
            None => unreachable!("wait_for"),
        }
    }

    /// A consulta que vale para `dir`, começando uma se não houver ou se a atual ficou velha.
    fn catalog_query(&self, dir: PathBuf, refresh: bool) -> watch::Receiver<Answer> {
        let mut queries = self.catalogs.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, answer)) = queries.get(&dir)
            && !refresh
            && at.elapsed() < FRESH
            && !matches!(*answer.borrow(), Some(Err(_)))
        {
            return answer.clone();
        }
        let (tx, rx) = watch::channel(None);
        queries.insert(dir.clone(), (Instant::now(), rx.clone()));
        let core = self.clone();
        tokio::spawn(async move {
            let (partial, mut partials) = mpsc::unbounded_channel();
            let forward = async {
                while let Some(catalog) = partials.recv().await {
                    tx.send_replace(Some(Ok((catalog, false))));
                }
            };
            let (result, ()) = tokio::join!(core.agent.catalog(&dir, partial), forward);
            tx.send_replace(Some(result.map(|c| (c, true)).map_err(|e| e.to_string())));
        });
        rx
    }

    pub async fn add_mcp_server(&self, workspace_id: &str, body: McpServerBody) -> Result<()> {
        let dir = self.agent_dir(workspace_id).await?;
        let config = config(&body)?;
        self.agent
            .add_mcp(&dir, body.scope.into(), body.name.trim(), &config)
            .await?;
        self.mcp_changed().await;
        Ok(())
    }

    pub async fn remove_mcp_server(
        &self,
        workspace_id: &str,
        name: &str,
        scope: McpScopeDto,
    ) -> Result<()> {
        let dir = self.agent_dir(workspace_id).await?;
        self.agent.remove_mcp(&dir, scope.into(), name).await?;
        self.mcp_changed().await;
        Ok(())
    }

    async fn mcp_changed(&self) {
        self.catalogs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        self.restart_agents().await;
    }
}
