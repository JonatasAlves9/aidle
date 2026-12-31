// SPDX-License-Identifier: AGPL-3.0-or-later

//! Um turno em andamento atravessa o reinício do daemon: dois núcleos sobre os mesmos dados.

mod common;

use std::sync::Arc;

use aidle_agent::ClaudeAdapter;
use aidle_daemon::{Config, Core, PermissionDecision};
use aidle_store::{EventType, SessionState, Store};
use common::{Env, new_session, ready_workspace, until_state};

/// Um daemon com supervisor e banco em arquivo.
fn daemon(dir: &std::path::Path) -> Core {
    let mut config = Config::new(dir.join("data"), dir.join("workspaces"));
    config.pr_check_interval = None;
    std::fs::create_dir_all(&config.data_dir).unwrap();
    let store = Store::open(config.db_path()).unwrap();
    let fake = aidle_agent::testing::fake_claude_path();
    let agent = ClaudeAdapter::with_program(&fake).with_host(&fake);
    Core::new(config, store, Arc::new(agent))
}

fn env() -> Env {
    let mut e = common::env();
    e.core = daemon(e._dir.path());
    e
}

async fn types(core: &Core, session: &str) -> Vec<EventType> {
    let events = core.list_session_events(session, 0, 100).await.unwrap();
    events.iter().map(|e| e.event_type).collect()
}

#[tokio::test]
async fn pedido_de_permissao_continua_valendo_depois_do_reinicio() {
    use EventType::*;
    let e = env();
    let ws = ready_workspace(&e, "oslo").await;
    let s = new_session(&e, &ws).await;
    let mut rx = e.core.bus.subscribe();
    e.core.send_message(&s.id, "tool touch a").await.unwrap();
    until_state(&mut rx, &s.id, SessionState::WaitingForUser).await;
    // dá tempo de o ator anotar o que já gravou
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    e.core.shutdown_sessions().await;

    let next = daemon(e._dir.path());
    assert_eq!(next.reconcile_sessions().await.unwrap(), 1);
    assert_eq!(next.live_count(), 1);
    let pending = next.pending_permissions(&s.id).await.unwrap();
    let request = pending[0].payload["requestId"].as_str().unwrap();

    let mut rx = next.bus.subscribe();
    next.respond_permission(&s.id, request, PermissionDecision::Allow)
        .await
        .unwrap();
    until_state(&mut rx, &s.id, SessionState::Idle).await;
    // nada repetido e nada perdido
    assert_eq!(
        types(&next, &s.id).await,
        [
            UserMessage,
            ToolUse,
            PermissionRequest,
            PermissionResolved,
            ToolResult,
            AssistantMessage,
            Usage
        ]
    );
    let events = next.list_session_events(&s.id, 0, 100).await.unwrap();
    // o comando original voltou ao agente: o pedido foi relido da saída dele
    assert!(
        events[4].payload["content"]
            .as_str()
            .unwrap()
            .contains("input=touch a")
    );
    next.shutdown_sessions().await;
}

#[tokio::test]
async fn turno_que_termina_sem_daemon_e_recolhido_depois() {
    let e = env();
    let ws = ready_workspace(&e, "riga").await;
    let s = new_session(&e, &ws).await;
    let mut rx = e.core.bus.subscribe();
    e.core.send_message(&s.id, "later").await.unwrap();
    until_state(&mut rx, &s.id, SessionState::Running).await;
    e.core.shutdown_sessions().await;
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;

    let next = daemon(e._dir.path());
    let mut rx = next.bus.subscribe();
    assert_eq!(next.reconcile_sessions().await.unwrap(), 1);
    until_state(&mut rx, &s.id, SessionState::Idle).await;
    let events = next.list_session_events(&s.id, 0, 100).await.unwrap();
    assert_eq!(events[1].payload["text"], "pronto");
    assert_eq!(next.session_cost_usd(&s.id).await.unwrap(), 0.01);

    // o processo reatado serve o próximo turno, e parar o encerra
    next.send_message(&s.id, "slow").await.unwrap();
    until_state(&mut rx, &s.id, SessionState::Running).await;
    next.cancel_session(&s.id).await.unwrap();
    assert_eq!(next.live_count(), 0);
    assert!(!e._dir.path().join("data/agents").join(&s.id).exists());
}
