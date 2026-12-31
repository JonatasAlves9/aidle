// SPDX-License-Identifier: AGPL-3.0-or-later
use std::ops::Deref;
use std::sync::Arc;

use aidle_agent::AgentAdapter;
use aidle_git::Git;
use aidle_host::{GhCli, GitHost};
use aidle_store::{Store, StoreError};

use crate::bus::Bus;
use crate::catalog::Catalogs;
use crate::config::Config;
use crate::error::{CoreError, Result};
use crate::sessions::Live;
use crate::task_updates::TaskUpdates;
use crate::terminals::Terminals;

pub struct Inner {
    pub config: Config,
    pub store: Store,
    pub git: Git,
    pub bus: Bus,
    pub agent: Arc<dyn AgentAdapter>,
    pub host: Box<dyn GitHost>,
    /// Sessões com processo de agente vivo.
    pub(crate) live: Live,
    /// Avisos de tarefas à espera do conductor (só em memória).
    pub(crate) updates: TaskUpdates,
    /// Terminais abertos (só em memória).
    pub(crate) terminals: Terminals,
    /// Uma execução de rotina começa de cada vez.
    pub(crate) routine_start: tokio::sync::Mutex<()>,
    /// Catálogo do agente por worktree.
    pub(crate) catalogs: Catalogs,
    /// Endereço do próprio `/mcp`, para o conductor. Vazio até a API estar escutando.
    pub(crate) mcp_url: std::sync::OnceLock<String>,
    /// O conductor é criado uma vez só.
    pub(crate) conductor_start: tokio::sync::Mutex<()>,
    /// O "Neste dia" já buscado (só em memória).
    pub(crate) curiosities: crate::curiosities::Curiosities,
}

/// O núcleo do daemon: store, git, agente e bus. Barato de clonar (é um `Arc`).
/// A API HTTP e os testes falam só com ele.
#[derive(Clone)]
pub struct Core {
    inner: Arc<Inner>,
}

impl Deref for Core {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.inner
    }
}

impl Core {
    pub fn new(config: Config, store: Store, agent: Arc<dyn AgentAdapter>) -> Self {
        let host = Box::new(GhCli::new(config.gh_program.clone()));
        Self {
            inner: Arc::new(Inner {
                host,
                config,
                store,
                git: Git::new(),
                bus: Bus::new(),
                agent,
                live: Live::default(),
                updates: TaskUpdates::default(),
                terminals: Terminals::default(),
                routine_start: Default::default(),
                catalogs: Default::default(),
                mcp_url: Default::default(),
                conductor_start: Default::default(),
                curiosities: Default::default(),
            }),
        }
    }

    /// Informa onde a API escuta (loopback), para o conductor chamar o `/mcp`. Só vale a
    /// primeira chamada.
    pub fn set_listen_addr(&self, addr: std::net::SocketAddr) {
        let _ = self.mcp_url.set(format!("http://{addr}/mcp"));
    }

    /// Roda uma operação do store fora das threads async (o store é síncrono, ADR 0007).
    pub async fn db<T, F>(&self, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&Store) -> std::result::Result<T, StoreError> + Send + 'static,
    {
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || f(&store))
            .await
            .map_err(|e| CoreError::Internal(e.to_string()))?
            .map_err(Into::into)
    }
}
