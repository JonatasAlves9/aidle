// SPDX-License-Identifier: AGPL-3.0-or-later
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::process::AgentPermissionMode;

/// Uso de tokens de um turno.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_creation_tokens: u64,
}

/// Quanto da janela de contexto a conversa ocupa.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContextUsage {
    pub tokens: Option<u64>,
    pub window: Option<u64>,
}

/// Uso das janelas de limite da conta, de 0 a 1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RateLimits {
    pub five_hour: Option<f64>,
    pub seven_day: Option<f64>,
}

/// Um servidor MCP que o agente carregou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServer {
    pub name: String,
    /// Como o agente informa: `connected`, `pending`, `needs-auth`, `failed`, `disabled`.
    pub status: String,
    /// Ferramentas que o servidor oferece ao agente.
    pub tools: u32,
}

/// Evento normalizado, independente do agente. O daemon converte cada um em `session_events`
/// (ou, no caso de `TextDelta`, só repassa pelo WebSocket).
#[derive(Debug, Clone, PartialEq)]
pub enum AgentEvent {
    /// O agente começou (traz o id para `--resume`). No Claude Code só vem depois da primeira
    /// mensagem do usuário.
    Started {
        agent_session_id: String,
        model: String,
    },
    /// Mudança de estado informada pelo agente (`running`, `idle`, `requires_action`).
    StateChanged {
        state: String,
    },
    /// O próprio agente trocou o modo de permissão (ex.: o usuário aprovou um plano).
    PermissionModeChanged {
        mode: AgentPermissionMode,
    },
    AssistantMessage {
        message_id: String,
        text: String,
    },
    ToolUse {
        tool_use_id: String,
        name: String,
        input: Value,
    },
    ToolResult {
        tool_use_id: String,
        is_error: bool,
        content: String,
    },
    /// O agente está **bloqueado** esperando a decisão (`AgentProcess::respond_permission`).
    PermissionRequest {
        request_id: String,
        tool_use_id: Option<String>,
        tool_name: String,
        input: Value,
        description: Option<String>,
        /// `permission_suggestions` do agente, opacas para o núcleo.
        suggestions: Vec<Value>,
    },
    /// O agente resumiu a conversa para liberar contexto (`/compact`, ou sozinho perto do limite).
    ContextCompacted {
        automatic: bool,
        pre_tokens: Option<u64>,
        /// A estimativa do próprio agente; o número exato vem no turno seguinte.
        post_tokens: Option<u64>,
    },
    /// A conversa recomeçou do zero (`/clear`). O id para `--resume` muda no próximo `Started`.
    ContextCleared,
    /// Uso no meio de um turno; os números finais vêm no `TurnFinished`.
    Progress {
        context: ContextUsage,
        limits: Option<RateLimits>,
    },
    /// Pedaço de texto em streaming; a mensagem completa chega depois em `AssistantMessage`.
    TextDelta {
        text: String,
    },
    /// Fim do turno (o `result` do Claude Code).
    TurnFinished {
        ok: bool,
        error: Option<String>,
        /// Custo **deste turno**. O `total_cost_usd` do agente é acumulado por processo; o
        /// [`Normalizer`](crate::Normalizer) grava a diferença.
        turn_cost_usd: f64,
        usage: TurnUsage,
        context: ContextUsage,
        /// O último aviso de limite deste processo, se houve.
        limits: Option<RateLimits>,
        /// `none` quando a conta é uma assinatura (sem chave de API).
        api_key_source: Option<String>,
        /// Os servidores MCP do início do turno; `None` se o agente não informou.
        mcp_servers: Option<Vec<McpServer>>,
    },
    /// O processo terminou (último evento de um processo). `stderr_tail` ajuda a diagnosticar
    /// falhas de início, como uma sessão para retomar que não existe.
    Exited {
        code: Option<i32>,
        stderr_tail: String,
    },
}
