// SPDX-License-Identifier: AGPL-3.0-or-later

//! O envio que o conductor só faz com o seu sim: uma mensagem para uma sessão em modo
//! automático, que rodaria sem você ver.
//!
//! O pedido é um `permission_request` do próprio daemon na conversa do conductor, respondido pela
//! mesma rota dos outros. Quem o guarda é o ator da sessão (ver `crate::sessions`): parar o turno,
//! o fim dele ou a morte do agente o anulam. Os guardrails e o `aidle.json` não passam por aqui,
//! então não há regra que o aprove.
//!
//! A ferramenta MCP fica esperando a resposta: é o turno do conductor que está parado.

use std::future::Future;
use std::pin::Pin;

use aidle_store::{Session, Workspace};
use serde_json::json;
use tokio::sync::{mpsc, oneshot};

use crate::core::Core;
use crate::sessions::{BUSY, SessionCmd};

/// Começo do `requestId` dos pedidos que são do daemon, e não do agente.
pub(crate) const PREFIX: &str = "aidle-approval-";
/// O `toolName` do cartão.
pub(crate) const TOOL: &str = "SendToAutomaticSession";

/// O que vai ser enviado se você aprovar: exatamente o que o cartão mostra.
pub(crate) struct Outgoing {
    pub session_id: String,
    pub text: String,
}

/// Por que não foi, em inglês: vai para o conductor e para o cartão.
pub(crate) type Outcome = std::result::Result<(), String>;

/// Retira o pedido se quem esperava a resposta desistir (a conexão do MCP caiu).
struct Withdraw {
    tx: mpsc::UnboundedSender<SessionCmd>,
    request_id: String,
}

impl Drop for Withdraw {
    fn drop(&mut self) {
        // sem efeito se o pedido já foi decidido
        let _ = self.tx.send(SessionCmd::Withdraw {
            request_id: self.request_id.clone(),
            reason: "the conductor stopped waiting for the answer".into(),
        });
    }
}

/// Um caractere que não aparece na tela, ou que muda a ordem do que aparece: o cartão não
/// mostraria o que o agente vai ler.
pub(crate) fn hidden_character(text: &str) -> Option<char> {
    text.chars().find(|&c| {
        (c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
            || matches!(c,
                '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
                | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
                | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}'
                | '\u{e0100}'..='\u{e01ef}')
    })
}

impl Core {
    /// Pede na conversa do conductor e só volta depois da resposta. `Ok` quer dizer enviada.
    pub(crate) async fn ask_to_send(
        &self,
        conductor: &str,
        target: &Session,
        workspace: &Workspace,
        text: &str,
    ) -> Outcome {
        let tx = self
            .session_channel(conductor)
            .ok_or("there is no turn in which to ask the user")?;
        let name = workspace.title.as_deref().unwrap_or(&workspace.name);
        let request_id = format!("{PREFIX}{}", uuid::Uuid::new_v4());
        let payload = json!({
            "requestId": request_id,
            "toolUseId": null,
            "toolName": TOOL,
            "input": {
                "workspaceId": workspace.id, "workspace": name,
                "sessionId": target.id, "session": target.title, "text": text,
            },
            "description": format!("Send a message to {name}, which runs in automatic mode"),
            "suggestions": [],
        });
        let (done, mut answer) = oneshot::channel();
        let _withdraw = Withdraw {
            tx: tx.clone(),
            request_id: request_id.clone(),
        };
        let gone = || "the turn ended before the user answered".to_string();
        tx.send(SessionCmd::Ask {
            request_id: request_id.clone(),
            payload,
            outgoing: Outgoing {
                session_id: target.id.clone(),
                text: text.to_string(),
            },
            done,
        })
        .map_err(|_| gone())?;
        let limit = self.config.approval_timeout;
        match tokio::time::timeout(limit, &mut answer).await {
            Ok(outcome) => outcome.map_err(|_| gone())?,
            Err(_) => {
                let reason = format!(
                    "the user did not answer within {} minutes",
                    limit.as_secs().div_ceil(60)
                );
                let _ = tx.send(SessionCmd::Withdraw { request_id, reason });
                // se a aprovação chegou primeiro, vale o que ela fez
                answer.await.map_err(|_| gone())?
            }
        }
    }

    /// Envia o que você aprovou, se ainda der. Em caixa: o ator que chama isto abre outro ator, e
    /// sem a caixa o compilador não fecha o ciclo de tipos.
    pub(crate) fn send_approved(
        &self,
        outgoing: Outgoing,
    ) -> Pin<Box<dyn Future<Output = Outcome> + Send>> {
        let core = self.clone();
        Box::pin(async move {
            crate::mcp::room(&core)?;
            core.send_message(&outgoing.session_id, &outgoing.text)
                .await
                .map_err(|e| match e.to_string() {
                    e if e.ends_with(BUSY) => "the session started working in the meantime".into(),
                    e => e,
                })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_the_card_would_not_show() {
        assert_eq!(hidden_character("run it\r\n\t- ok 👩‍💻 ✔️"), None);
        for c in ['\u{1b}', '\u{200b}', '\u{202e}', '\u{2066}', '\u{e0041}'] {
            assert_eq!(hidden_character(&format!("a{c}b")), Some(c), "{c:?}");
        }
    }
}
