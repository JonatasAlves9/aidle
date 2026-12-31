// SPDX-License-Identifier: AGPL-3.0-or-later
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use thiserror::Error;
use tokio::sync::mpsc;

use crate::event::AgentEvent;

#[derive(Debug, Error)]
pub enum AgentError {
    #[error("`claude` not found on PATH (install Claude Code and log in)")]
    NotInstalled,
    #[error("failed to start the agent: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("invalid argument for the agent: {0}")]
    InvalidArgument(String),
    #[error("unknown or already answered permission request: {0}")]
    UnknownPermissionRequest(String),
    #[error("{0}")]
    Command(String),
    #[error("the agent process has already exited")]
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
    /// O próprio Claude Code decide o que pode rodar sem perguntar.
    Auto,
}

#[derive(Debug, Clone)]
pub struct StartOpts {
    /// Diretório de trabalho: o worktree do workspace.
    pub cwd: PathBuf,
    pub model: Option<String>,
    /// `low`, `medium`, `high`, `xhigh` ou `max`; sem isso, o padrão do agente.
    pub effort: Option<String>,
    pub permission_mode: AgentPermissionMode,
    /// `agent_session_id` de uma sessão anterior (`--resume`).
    pub resume: Option<String>,
    /// Emitir `TextDelta` (streaming token a token).
    pub partial_messages: bool,
    /// Instruções somadas às do agente. Uma linha só: no Windows o `.cmd` não aceita mais.
    pub system_prompt: Option<String>,
    /// Ferramentas que não precisam de permissão (`Bash(gh pr list:*)`).
    pub allowed_tools: Vec<String>,
    /// Ferramentas negadas, em qualquer modo de permissão.
    pub disallowed_tools: Vec<String>,
    /// Configuração de servidores MCP (JSON). Com ela, só esses servidores são carregados.
    /// Vai para a linha de comando: segredo entra como `${VAR}`, com o valor em `env`.
    pub mcp_config: Option<String>,
    /// Variáveis a mais no ambiente do agente.
    pub env: Vec<(String, String)>,
    /// Pasta para rodar sob um supervisor, que sobrevive ao daemon. Só vale se o adapter
    /// tiver um.
    pub spool: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionDecision {
    /// Permitir só esta vez.
    Allow,
    /// Permitir e aplicar as regras sugeridas pelo agente (valem só para esta sessão).
    AllowAlways,
    /// Responder as perguntas do agente (`AskUserQuestion`): texto da pergunta → resposta.
    /// Várias opções de uma mesma pergunta vão separadas por ", ".
    Answer {
        answers: BTreeMap<String, String>,
    },
    Deny {
        message: Option<String>,
    },
}

/// Pergunta o tamanho da janela de contexto, que sem isso só viria no fim do turno.
pub(crate) fn context_request() -> String {
    let request = json!({"type": "control_request", "request_id": "aidle-context",
        "request": {"subtype": "get_context_usage"}});
    format!("{request}\n")
}

/// Linha a escrever no stdin, ordem de parar ou de soltar.
pub(crate) enum Command {
    Line(String),
    Kill,
    /// Deixa o processo rodando para um próximo daemon reatar.
    Detach,
}

/// Um evento e, quando é o último de uma linha da saída, até onde ela vai.
pub(crate) type Emitted = (AgentEvent, Option<u64>);

/// Pedidos de permissão ainda sem resposta: `request_id` → (input original, sugestões).
pub(crate) type Pending = Arc<Mutex<HashMap<String, (Value, Vec<Value>)>>>;

/// Handle de um processo de agente em execução.
///
/// Soltar o handle mata o processo, salvo depois de [`detach`](Self::detach). O último evento de um processo é sempre
/// [`AgentEvent::Exited`]; depois dele [`next_event`](Self::next_event) devolve `None`.
pub struct AgentProcess {
    commands: mpsc::UnboundedSender<Command>,
    events: mpsc::UnboundedReceiver<Emitted>,
    pending: Pending,
    /// Onde anotar o que já foi tratado. Só com supervisor, que permite reatar.
    cursor: Option<PathBuf>,
    position: Option<u64>,
}

impl AgentProcess {
    pub(crate) fn new(
        commands: mpsc::UnboundedSender<Command>,
        events: mpsc::UnboundedReceiver<Emitted>,
        pending: Pending,
        cursor: Option<PathBuf>,
    ) -> Self {
        Self {
            commands,
            events,
            pending,
            cursor,
            position: None,
        }
    }

    /// O processo continua se o daemon sair?
    pub fn detachable(&self) -> bool {
        self.cursor.is_some()
    }

    /// Solta um processo [`detachable`](Self::detachable): os eventos acabam sem `Exited`.
    pub fn detach(&self) {
        let _ = self.commands.send(Command::Detach);
    }

    /// Anota que os eventos recebidos até aqui estão salvos: quem reatar não os recebe de novo.
    pub fn commit(&self) {
        if let (Some(path), Some(position)) = (&self.cursor, self.position) {
            // se falhar, o pior caso é um evento repetido depois de um reinício
            let _ = crate::spool::write_atomic(path, &position.to_string());
        }
    }

    /// Envia uma mensagem do usuário (um turno).
    pub fn send(&self, text: &str) -> Result<(), AgentError> {
        let msg = json!({"type": "user", "message": {"role": "user", "content": text}});
        self.write(msg)
    }

    /// Troca o modo de permissão do processo vivo, inclusive no meio de um turno.
    pub fn set_permission_mode(&self, mode: AgentPermissionMode) -> Result<(), AgentError> {
        let mode = match mode {
            AgentPermissionMode::Ask => "default",
            AgentPermissionMode::Plan => "plan",
            AgentPermissionMode::AcceptEdits => "acceptEdits",
            AgentPermissionMode::Auto => "auto",
        };
        self.control(json!({"subtype": "set_permission_mode", "mode": mode}))
    }

    /// Troca o modelo do processo vivo.
    pub fn set_model(&self, model: &str) -> Result<(), AgentError> {
        self.control(json!({"subtype": "set_model", "model": model}))
    }

    /// Troca o esforço do processo vivo.
    pub fn set_effort(&self, effort: &str) -> Result<(), AgentError> {
        self.control(json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": effort}}))
    }

    fn control(&self, request: Value) -> Result<(), AgentError> {
        // O agente só exige que o id não se repita entre pedidos em aberto.
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = format!("aidle-{}", NEXT.fetch_add(1, Ordering::Relaxed));
        self.write(json!({"type": "control_request", "request_id": id, "request": request}))
    }

    /// Responde a um [`AgentEvent::PermissionRequest`]. Sem resposta o agente fica bloqueado.
    pub fn respond_permission(
        &self,
        request_id: &str,
        decision: PermissionDecision,
    ) -> Result<(), AgentError> {
        let (input, suggestions) = {
            let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            let unknown = || AgentError::UnknownPermissionRequest(request_id.into());
            // Conferido antes de consumir o pedido: um erro aqui não pode deixá-lo sem resposta.
            if matches!(decision, PermissionDecision::Answer { .. })
                && pending
                    .get(request_id)
                    .ok_or_else(unknown)?
                    .0
                    .get("questions")
                    .is_none()
            {
                return Err(AgentError::InvalidArgument(
                    "this request is not a question".into(),
                ));
            }
            pending.remove(request_id).ok_or_else(unknown)?
        };
        let response = match decision {
            PermissionDecision::Allow => json!({"behavior": "allow", "updatedInput": input}),
            PermissionDecision::AllowAlways => {
                json!({"behavior": "allow", "updatedInput": input,
                       "updatedPermissions": session_rules(suggestions)})
            }
            PermissionDecision::Answer { answers } => {
                let mut input = input;
                input["answers"] = json!(answers);
                json!({"behavior": "allow", "updatedInput": input})
            }
            PermissionDecision::Deny { message } => json!({
                "behavior": "deny",
                "message": message.unwrap_or_else(|| "Denied by the user".into())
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
        let (event, position) = self.events.recv().await?;
        if position.is_some() {
            self.position = position;
        }
        Some(event)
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
