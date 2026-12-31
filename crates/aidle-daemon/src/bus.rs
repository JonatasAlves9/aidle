// SPDX-License-Identifier: AGPL-3.0-or-later
use aidle_agent::{ContextUsage, RateLimits};
use std::sync::Arc;

use aidle_store::{Section, Session, SessionEvent, Workspace};
use tokio::sync::broadcast;

/// Eventos internos, repassados a cada cliente WebSocket.
#[derive(Debug, Clone)]
pub enum ServerEvent {
    /// Workspace criado ou alterado (estado, progresso do setup, status, arquivado).
    WorkspaceUpdated(Workspace),
    /// Sessão criada ou alterada (estado, modelo, modo de permissão, título).
    SessionUpdated(Session),
    /// Evento já gravado em `session_events` (o `id` serve de `lastEventId`).
    SessionEvent(SessionEvent),
    /// Texto parcial em streaming. **Não é gravado**; a mensagem completa vem depois.
    SessionDelta { session_id: String, text: String },
    /// Uso no meio de um turno. **Não é gravado**; o evento `usage` do fim substitui.
    SessionUsage {
        session_id: String,
        context: ContextUsage,
        limits: Option<RateLimits>,
    },
    /// Rotinas ou execuções mudaram: o cliente busca a lista de novo.
    RoutinesChanged,
    /// Seções criadas, renomeadas ou excluídas: a lista nova inteira.
    SectionsChanged(Vec<Section>),
    /// Personagens criados, removidos ou o ativo trocado: o cliente busca a lista de novo.
    CharactersChanged,
}

/// Fan-out em memória. Quem fica para trás perde eventos (`RecvError::Lagged`) e deve refazer
/// o snapshot; os eventos de sessão podem ser relidos do banco.
#[derive(Clone)]
pub struct Bus {
    tx: broadcast::Sender<Arc<ServerEvent>>,
}

impl Bus {
    pub fn new() -> Self {
        Self {
            tx: broadcast::channel(4096).0,
        }
    }

    pub fn publish(&self, event: ServerEvent) {
        // Sem ouvintes não é erro.
        let _ = self.tx.send(Arc::new(event));
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<ServerEvent>> {
        self.tx.subscribe()
    }
}

impl Default for Bus {
    fn default() -> Self {
        Self::new()
    }
}
