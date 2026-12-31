// SPDX-License-Identifier: AGPL-3.0-or-later

//! Adapters de agentes de código do Aidle.
//!
//! O núcleo só conhece a interface [`AgentAdapter`] e os eventos normalizados
//! ([`AgentEvent`]). O adapter do Claude Code fala `stream-json` pela CLI (spike M1,
//! `docs/spikes/m1-claude-stream.md`).

use std::path::Path;
use std::pin::Pin;

use serde_json::Value;
use tokio::sync::mpsc;

mod catalog;
mod claude;
mod event;
mod locate;
mod normalize;
mod process;
mod spool;
pub mod testing;

pub use catalog::{Catalog, McpEntry, McpScope, SlashCommand, Subagent};
pub use claude::ClaudeAdapter;
pub use event::{AgentEvent, ContextUsage, McpServer, RateLimits, TurnUsage};
pub use locate::AgentStatus;
pub use normalize::Normalizer;
pub use process::{AgentError, AgentPermissionMode, AgentProcess, PermissionDecision, StartOpts};
pub use spool::{HOST_ARG, run_host};

/// Resultado assíncrono dos métodos de [`AgentAdapter`] (a trait precisa ser usável como `dyn`).
pub type AgentFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, AgentError>> + Send + 'a>>;

/// Um agente que o daemon sabe iniciar.
pub trait AgentAdapter: Send + Sync {
    /// Identificador gravado em `sessions.agent` (`claude-code`).
    fn id(&self) -> &'static str;

    /// Inicia um processo do agente. O processo só começa a trabalhar quando recebe a primeira
    /// mensagem ([`AgentProcess::send`]).
    fn start(&self, opts: StartOpts) -> Result<AgentProcess, AgentError>;

    /// Reata com um processo deixado em `spool` por um daemon anterior. `None` se não há um.
    fn attach(&self, spool: &std::path::Path, open_requests: &[String]) -> Option<AgentProcess>;

    /// Se o agente está instalado e autenticado nesta máquina. Procura de novo a cada chamada.
    fn status(&self) -> Pin<Box<dyn Future<Output = AgentStatus> + Send + '_>>;

    /// Comandos, skills, agents e servidores MCP disponíveis em `cwd`. Enquanto servidores MCP
    /// conectam, versões incompletas vão por `partial`.
    fn catalog<'a>(
        &'a self,
        cwd: &'a Path,
        partial: mpsc::UnboundedSender<Catalog>,
    ) -> AgentFuture<'a, Catalog>;

    /// Grava um servidor MCP; `config` é o JSON dele (`type`, `url` ou `command`...).
    fn add_mcp<'a>(
        &'a self,
        cwd: &'a Path,
        scope: McpScope,
        name: &'a str,
        config: &'a Value,
    ) -> AgentFuture<'a, ()>;

    fn remove_mcp<'a>(
        &'a self,
        cwd: &'a Path,
        scope: McpScope,
        name: &'a str,
    ) -> AgentFuture<'a, ()>;
}
