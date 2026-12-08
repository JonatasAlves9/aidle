// SPDX-License-Identifier: AGPL-3.0-or-later

//! Adapters de agentes de código do Aidle.
//!
//! O núcleo só conhece a interface [`AgentAdapter`] e os eventos normalizados
//! ([`AgentEvent`]). O adapter do Claude Code fala `stream-json` pela CLI (spike M1,
//! `docs/spikes/m1-claude-stream.md`).

mod claude;
mod event;
mod normalize;
mod process;
mod spool;
pub mod testing;

pub use claude::ClaudeAdapter;
pub use event::{AgentEvent, ContextUsage, McpServer, RateLimits, TurnUsage};
pub use normalize::Normalizer;
pub use process::{AgentError, AgentPermissionMode, AgentProcess, PermissionDecision, StartOpts};
pub use spool::{HOST_ARG, run_host};

/// Um agente que o daemon sabe iniciar.
pub trait AgentAdapter: Send + Sync {
    /// Identificador gravado em `sessions.agent` (`claude-code`).
    fn id(&self) -> &'static str;

    /// Inicia um processo do agente. O processo só começa a trabalhar quando recebe a primeira
    /// mensagem ([`AgentProcess::send`]).
    fn start(&self, opts: StartOpts) -> Result<AgentProcess, AgentError>;

    /// Reata com um processo deixado em `spool` por um daemon anterior. `None` se não há um.
    fn attach(&self, spool: &std::path::Path, open_requests: &[String]) -> Option<AgentProcess>;
}
