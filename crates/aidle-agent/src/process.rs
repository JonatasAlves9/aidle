use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use thiserror::Error;
use tokio::sync::mpsc;

use crate::event::AgentEvent;

#[derive(Debug, Error)]
pub enum AgentError {
    #[error("`claude` não encontrado no PATH (instale o Claude Code e faça login)")]
    NotInstalled,
    #[error("falha ao iniciar o agente: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("argumento inválido para o agente: {0}")]
    InvalidArgument(String),
    #[error("pedido de permissão desconhecido ou já respondido: {0}")]
    UnknownPermissionRequest(String),
    #[error("o processo do agente já terminou")]
    ProcessGone,
}

/// Modo de permissão da sessão, já na linguagem do agente genérico.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentPermissionMode {
    /// Pergunta antes de cada ferramenta.
    Ask,
    /// Só planeja, sem executar.
    Plan,
    /// Aceita edições de arquivo sem perguntar.
    AcceptEdits,
}

#[derive(Debug, Clone)]
pub struct StartOpts {
    /// Diretório de trabalho: o worktree do workspace.
    pub cwd: PathBuf,
    pub model: Option<String>,
    pub permission_mode: AgentPermissionMode,
    /// `agent_session_id` de uma sessão anterior (`--resume`).
    pub resume: Option<String>,
    /// Emitir `TextDelta` (streaming token a token).
    pub partial_messages: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionDecision {
    /// Permitir só esta vez.
    Allow,
    /// Permitir e aplicar as regras sugeridas pelo agente (valem só para esta sessão).
    AllowAlways,
    Deny {
        message: Option<String>,
    },
}

/// Linha a escrever no stdin ou ordem de parar.
pub(crate) enum Command {
    Line(String),
    Kill,
}

/// Pedidos de permissão ainda sem resposta: `request_id` → (input original, sugestões).
pub(crate) type Pending = Arc<Mutex<HashMap<String, (Value, Vec<Value>)>>>;

/// Handle de um processo de agente em execução.
///
/// Soltar o handle mata o processo. O último evento de um processo é sempre
/// [`AgentEvent::Exited`]; depois dele [`next_event`](Self::next_event) devolve `None`.
pub struct AgentProcess {
    pub(crate) commands: mpsc::UnboundedSender<Command>,
    pub(crate) events: mpsc::UnboundedReceiver<AgentEvent>,
    pub(crate) pending: Pending,
}

impl AgentProcess {
    /// Envia uma mensagem do usuário (um turno).
    pub fn send(&self, text: &str) -> Result<(), AgentError> {
        let msg = json!({"type": "user", "message": {"role": "user", "content": text}});
        self.write(msg)
    }

    /// Responde a um [`AgentEvent::PermissionRequest`]. Sem resposta o agente fica bloqueado.
    pub fn respond_permission(
        &self,
        request_id: &str,
        decision: PermissionDecision,
    ) -> Result<(), AgentError> {
        let (input, suggestions) = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(request_id)
            .ok_or_else(|| AgentError::UnknownPermissionRequest(request_id.into()))?;
        let response = match decision {
            PermissionDecision::Allow => json!({"behavior": "allow", "updatedInput": input}),
            PermissionDecision::AllowAlways => {
                json!({"behavior": "allow", "updatedInput": input,
                       "updatedPermissions": session_rules(suggestions)})
            }
            PermissionDecision::Deny { message } => json!({
                "behavior": "deny",
                "message": message.unwrap_or_else(|| "Negado pelo usuário".into())
            }),
        };
        self.write(json!({"type": "control_response", "response": {
            "subtype": "success", "request_id": request_id, "response": response}}))
    }

    /// Mata o processo (cancelamento, validado no spike: encerra em milissegundos).
    pub fn cancel(&self) {
        let _ = self.commands.send(Command::Kill);
    }

    /// Próximo evento, ou `None` depois de `Exited`.
    pub async fn next_event(&mut self) -> Option<AgentEvent> {
        self.events.recv().await
    }

    fn write(&self, msg: Value) -> Result<(), AgentError> {
        self.commands
            .send(Command::Line(format!("{msg}\n")))
            .map_err(|_| AgentError::ProcessGone)
    }
}

/// "Sempre permitir": só as regras (`addRules`), e com destino `session`. O destino que o
/// agente sugere (`localSettings`) gravaria `.claude/settings.local.json` dentro do worktree.
fn session_rules(suggestions: Vec<Value>) -> Vec<Value> {
    suggestions
        .into_iter()
        .filter(|s| s["type"] == "addRules")
        .map(|mut s| {
            s["destination"] = json!("session");
            s
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sempre_permitir_vale_so_para_a_sessao() {
        let rules = session_rules(vec![
            json!({"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"touch a"}],"behavior":"allow","destination":"localSettings"}),
            json!({"type":"addDirectories","directories":["/x"],"destination":"session"}),
            json!({"type":"setMode","mode":"acceptEdits","destination":"session"}),
        ]);
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0]["destination"], "session");
        assert_eq!(rules[0]["rules"][0]["ruleContent"], "touch a");
    }
}
