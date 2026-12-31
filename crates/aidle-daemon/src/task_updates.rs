// SPDX-License-Identifier: AGPL-3.0-or-later

//! Acorda o conductor quando uma tarefa dele precisa de atenção.
//!
//! "Tarefa" é um workspace cujo `parent_session_id` é a conversa do conductor. Quando uma sessão
//! dele termina um turno, para esperando o usuário ou falha, o aviso entra numa fila. Os avisos
//! de alguns segundos viram **uma** mensagem de usuário na conversa do conductor, entregue só
//! quando ela está ociosa, e no máximo [`WAKEUPS`] vezes por janela.
//!
//! Parar ou arquivar não avisa: quem mata o processo (o conductor com `stop_session` e
//! `archive_workspace`, ou o usuário) não passa por nenhum dos pontos que avisam.
//!
//! A fila vive **só em memória**: um reinício do daemon não reenvia o que estava nela. O
//! conductor recupera o estado com `list_workspaces` e `get_session`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use aidle_agent::ContextUsage;
use aidle_store::{SessionState, WorkspaceKind};
use serde_json::json;

use crate::core::Core;
use crate::error::{CoreError, Result};
use crate::sessions::{BUSY, shorten};

/// Entregas por conductor dentro de `Config::task_update_window`: trava contra um laço em que
/// cada despertar provoca o próximo.
const WAKEUPS: usize = 6;
/// Quanto da última resposta do agente (e de um erro ou pedido) entra no aviso.
const QUOTE_CHARS: usize = 600;
/// Acima disto (em % da janela) o conductor é compactado antes de receber um aviso.
const COMPACT_ABOVE_PERCENT: u64 = 80;
/// `source` da mensagem `/compact` que o daemon manda sozinho. A UI e a busca a tratam como
/// coisa do sistema, não como algo que o usuário escreveu.
pub(crate) const AUTO_COMPACT: &str = "auto_compact";

/// O que aconteceu com uma tarefa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaskState {
    Finished,
    NeedsUser,
    Failed,
    /// Uma mensagem que o conductor pediu para mandar e que o reinício do daemon descartou.
    NotSent,
}

impl TaskState {
    fn as_str(self) -> &'static str {
        match self {
            TaskState::Finished => "finished",
            TaskState::NeedsUser => "needs_user",
            TaskState::Failed => "failed",
            TaskState::NotSent => "not_sent",
        }
    }
}

#[derive(Debug, Clone)]
struct Notice {
    workspace_id: String,
    session_id: String,
    state: TaskState,
    error: Option<String>,
}

impl Notice {
    /// O estado mais novo de uma sessão vale; o de uma mensagem não enviada é outro assunto.
    fn replaced_by(&self, newer: &Notice) -> bool {
        self.session_id == newer.session_id
            && (self.state == TaskState::NotSent) == (newer.state == TaskState::NotSent)
    }
}

/// A fila de um conductor.
#[derive(Default)]
struct Inbox {
    /// Um aviso por sessão: o estado mais novo vale.
    notices: Vec<Notice>,
    /// Quando chegou o mais antigo da fila (a coalescência conta daqui).
    since: Option<Instant>,
    /// Entregas recentes, para o limite por janela.
    sent: VecDeque<Instant>,
    /// Já há uma task esperando para entregar.
    scheduled: bool,
    /// Já se compactou desde a última entrega: se não bastou, entrega assim mesmo.
    compacted: bool,
}

#[derive(Default)]
struct State {
    /// O daemon está saindo: nada de abrir agente.
    closed: bool,
    inboxes: HashMap<String, Inbox>,
    /// Sessões cujo último turno acabou com o contexto quase cheio.
    full: HashSet<String>,
}

#[derive(Default)]
pub(crate) struct TaskUpdates(Mutex<State>);

impl TaskUpdates {
    // Ordem das travas: esta antes de `Core::live`, nunca o contrário.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Core {
    /// Uma sessão mudou de um jeito que interessa. Sem efeito se ela não for de uma tarefa do
    /// conductor.
    pub(crate) async fn task_changed(
        &self,
        session_id: &str,
        state: TaskState,
        error: Option<String>,
    ) {
        let Some((conductor, workspace_id)) = self.task_parent(session_id).await else {
            return;
        };
        self.queue_notice(
            &conductor,
            Notice {
                workspace_id,
                session_id: session_id.into(),
                state,
                error,
            },
        );
    }

    /// Avisa o conductor de que um envio que esperava a sua resposta foi descartado.
    pub(crate) fn queue_not_sent(&self, conductor: &str, workspace_id: String, session_id: String) {
        self.queue_notice(
            conductor,
            Notice {
                workspace_id,
                session_id,
                state: TaskState::NotSent,
                error: Some(
                    "your message was not sent: the Aidle daemon restarted before the user \
                     answered"
                        .into(),
                ),
            },
        );
    }

    fn queue_notice(&self, conductor: &str, notice: Notice) {
        {
            let mut all = self.updates.lock();
            let inbox = all.inboxes.entry(conductor.into()).or_default();
            inbox.notices.retain(|n| !n.replaced_by(&notice));
            inbox.notices.push(notice);
            inbox.since.get_or_insert_with(Instant::now);
        }
        self.schedule_task_updates(conductor);
    }

    /// `(conversa do conductor, workspace)` se a sessão é de uma tarefa dele.
    async fn task_parent(&self, session_id: &str) -> Option<(String, String)> {
        let session = self.get_session(session_id).await.ok()?;
        let ws = self.get_workspace(&session.workspace_id).await.ok()?;
        let parent = self
            .get_session(ws.parent_session_id.as_deref()?)
            .await
            .ok()?;
        let home = self.get_workspace(&parent.workspace_id).await.ok()?;
        (parent.state != SessionState::Archived && home.kind == WorkspaceKind::Conductor)
            .then_some((parent.id, ws.id))
    }

    /// Tira de todas as filas os avisos **sobre** uma sessão (ela foi parada ou excluída): parar
    /// uma tarefa não avisa. A fila da própria sessão, se ela for um conductor, fica: os avisos
    /// dela são de outras tarefas e continuam valendo.
    pub(crate) fn forget_task_notices(&self, session_id: &str) {
        let mut all = self.updates.lock();
        for inbox in all.inboxes.values_mut() {
            inbox.notices.retain(|n| n.session_id != session_id);
            if inbox.notices.is_empty() {
                inbox.since = None;
            }
        }
    }

    /// A conversa foi excluída: some também a fila dela e a marca de contexto cheio.
    pub(crate) fn forget_task_inbox(&self, session_id: &str) {
        let mut all = self.updates.lock();
        all.inboxes.remove(session_id);
        all.full.remove(session_id);
    }

    /// Daemon saindo: nenhuma entrega a partir daqui.
    pub(crate) fn close_task_updates(&self) {
        self.updates.lock().closed = true;
    }

    /// Chamada no fim de todo turno: se a sessão é um conductor com avisos na fila, entrega.
    pub(crate) fn turn_ended(&self, session_id: &str, context: Option<ContextUsage>) {
        if let Some(ContextUsage {
            tokens: Some(tokens),
            window: Some(window),
        }) = context
        {
            let mut all = self.updates.lock();
            if tokens.saturating_mul(100) > window.saturating_mul(COMPACT_ABOVE_PERCENT) {
                all.full.insert(session_id.into());
            } else {
                all.full.remove(session_id);
            }
        }
        self.schedule_task_updates(session_id);
    }

    /// Põe uma task para entregar a fila, se há o que entregar, ninguém já vai fazê-lo e a
    /// conversa está ociosa. Ocupada, quem chama de novo é o fim do turno ([`Core::turn_ended`]).
    fn schedule_task_updates(&self, conductor: &str) {
        let mut all = self.updates.lock();
        if all.closed {
            return;
        }
        let Some(inbox) = all.inboxes.get_mut(conductor) else {
            return;
        };
        if inbox.scheduled || inbox.notices.is_empty() || self.is_working(conductor) {
            return;
        }
        inbox.scheduled = true;
        tokio::spawn(flush(self.clone(), conductor.to_string()));
    }

    /// Quanto falta para poder entregar: o resto da coalescência ou do limite por janela.
    fn task_updates_wait(&self, conductor: &str) -> Option<std::time::Duration> {
        let mut all = self.updates.lock();
        let inbox = all.inboxes.get_mut(conductor)?;
        let now = Instant::now();
        let window = self.config.task_update_window;
        while inbox.sent.front().is_some_and(|t| now - *t >= window) {
            inbox.sent.pop_front();
        }
        let mut at = inbox.since? + self.config.task_update_delay;
        if inbox.sent.len() >= WAKEUPS
            && let Some(oldest) = inbox.sent.front()
        {
            at = at.max(*oldest + window);
        }
        Some(at.saturating_duration_since(now))
    }

    /// Entrega a fila inteira numa mensagem. Se não der, os avisos voltam para ela.
    async fn deliver_task_updates(&self, conductor: &str) -> Result<()> {
        // o fim do turno do `/compact` chama a entrega de novo, com a fila intacta
        if self.wants_compaction(conductor) {
            // com a marca, a conversa mostra uma nota e não "você disse /compact"
            let marker = json!({"source": AUTO_COMPACT});
            return self
                .send_user_message(conductor, "/compact", Some(marker))
                .await;
        }
        let notices = match self.updates.lock().inboxes.get_mut(conductor) {
            Some(inbox) => {
                inbox.since = None;
                std::mem::take(&mut inbox.notices)
            }
            None => return Ok(()),
        };
        let mut entries = vec![];
        let mut tasks = vec![];
        for n in &notices {
            if let Some(entry) = self.describe(n).await {
                entries.push(entry);
                tasks.push(
                    json!({"workspaceId": n.workspace_id, "sessionId": n.session_id,
                    "state": n.state.as_str()}),
                );
            }
        }
        if entries.is_empty() {
            return Ok(());
        }
        let text = format!("[task update]\n{}", entries.join("\n"));
        let marker = json!({"source": "task_update", "tasks": tasks});
        let sent = self.send_user_message(conductor, &text, Some(marker)).await;
        let mut all = self.updates.lock();
        if let Some(inbox) = all.inboxes.get_mut(conductor) {
            match &sent {
                Ok(()) => {
                    inbox.sent.push_back(Instant::now());
                    inbox.compacted = false;
                }
                // o que chegou enquanto isso é mais novo e prevalece
                Err(_) => {
                    let newer = std::mem::take(&mut inbox.notices);
                    inbox.notices = notices
                        .into_iter()
                        .filter(|n| !newer.iter().any(|m| n.replaced_by(m)))
                        .collect();
                    inbox.notices.extend(newer);
                    inbox.since.get_or_insert_with(Instant::now);
                }
            }
        }
        sent
    }

    fn wants_compaction(&self, conductor: &str) -> bool {
        let mut all = self.updates.lock();
        let State { inboxes, full, .. } = &mut *all;
        match inboxes.get_mut(conductor) {
            Some(inbox) if !inbox.compacted && full.remove(conductor) => {
                inbox.compacted = true;
                true
            }
            _ => false,
        }
    }

    /// O trecho da mensagem sobre uma tarefa. `None` se o aviso envelheceu: o workspace ou a
    /// sessão sumiram, o pedido já foi respondido ou a sessão voltou a trabalhar.
    async fn describe(&self, n: &Notice) -> Option<String> {
        let session = self.get_session(&n.session_id).await.ok()?;
        let ws = self.get_workspace(&n.workspace_id).await.ok()?;
        let stale = match n.state {
            TaskState::NeedsUser => session.state != SessionState::WaitingForUser,
            TaskState::Finished | TaskState::Failed => self.is_working(&n.session_id),
            TaskState::NotSent => false,
        };
        if stale
            || session.state == SessionState::Archived
            || ws.state == aidle_store::WorkspaceState::Archived
        {
            return None;
        }
        let name = ws.title.as_deref().unwrap_or(&ws.name);
        let mut out = format!(
            "- {name} (workspaceId: {}, sessionId: {}): {}",
            ws.id,
            session.id,
            n.state.as_str()
        );
        if let Some(error) = &n.error {
            out.push_str(&format!("\n  Error: {}", quote(error)));
        }
        if n.state != TaskState::NotSent
            && let Ok(Some(last)) = self.last_assistant_message(&n.session_id).await
            && let Some(text) = last.payload["text"].as_str()
        {
            out.push_str(&format!("\n  Last reply: {}", quote(text)));
        }
        if n.state == TaskState::NeedsUser {
            for request in self.pending_permissions(&n.session_id).await.ok()? {
                let tool = request.payload["toolName"].as_str().unwrap_or("?");
                out.push_str(&format!("\n  Pending: {tool}"));
                if let Some(what) = request.payload["description"].as_str() {
                    out.push_str(&format!(" - {}", quote(what)));
                }
            }
            out.push_str("\n  Only the user can approve or answer this, in the Aidle app.");
        }
        Some(out)
    }
}

/// Numa linha só, para o que o outro agente escreveu não se confundir com a estrutura do aviso.
fn quote(text: &str) -> String {
    shorten(
        &text.split_whitespace().collect::<Vec<_>>().join(" "),
        QUOTE_CHARS,
    )
}

/// A task de entrega. Devolve um future em caixa: ela abre um agente, cujo ator pode agendar
/// outra entrega, e sem a caixa o compilador não fecha o ciclo de tipos.
fn flush(core: Core, conductor: String) -> Pin<Box<dyn Future<Output = ()> + Send>> {
    Box::pin(async move {
        // mais avisos podem chegar durante a espera: recalcula até vencer
        while let Some(wait) = core.task_updates_wait(&conductor) {
            if wait.is_zero() {
                break;
            }
            tokio::time::sleep(wait).await;
        }
        let result = if core.updates.lock().closed || core.is_working(&conductor) {
            Ok(())
        } else {
            core.deliver_task_updates(&conductor).await
        };
        if let Some(inbox) = core.updates.lock().inboxes.get_mut(&conductor) {
            inbox.scheduled = false;
        }
        match result {
            // o turno pode ter acabado antes de `scheduled` voltar a `false`
            Ok(()) => core.schedule_task_updates(&conductor),
            Err(CoreError::Conflict(why)) if why == BUSY => core.schedule_task_updates(&conductor),
            // tentar de novo já daria no mesmo: fica para o próximo aviso ou fim de turno
            Err(e) => tracing::warn!(session = %conductor, "aviso de tarefa não entregue: {e}"),
        }
    })
}
