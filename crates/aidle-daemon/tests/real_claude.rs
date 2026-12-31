// SPDX-License-Identifier: AGPL-3.0-or-later

//! Ponta a ponta com o `claude` real: gasta tokens, então só roda com
//! `cargo test -p aidle-daemon --test real_claude -- --ignored`.

mod common;

use std::sync::Arc;

use aidle_agent::ClaudeAdapter;
use aidle_daemon::{Config, Core, PermissionDecision, ServerEvent};
use aidle_store::{EventType, SessionPatch, SessionState, Store};
use common::*;

#[tokio::test]
#[ignore = "usa o claude real"]
async fn conversa_e_permissao_com_o_claude_real() {
    let mut e = env();
    let cfg = Config::new(e._dir.path().join("data"), e._dir.path().join("workspaces"));
    e.core = Core::new(
        cfg,
        Store::open_in_memory().unwrap(),
        Arc::new(ClaudeAdapter::detect().expect("claude no PATH")),
    );
    let ws = ready_workspace(&e, "real").await;
    let s = new_session(&e, &ws).await;
    let mut rx = e.core.bus.subscribe();

    e.core
        .send_message(
            &s.id,
            "Use the Bash tool to run exactly: touch ola.txt . Then reply only: pronto",
        )
        .await
        .unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::WaitingForUser).await;
    let req = find_event(&seen, &s.id, EventType::PermissionRequest).expect("pedido");
    assert!(!std::path::Path::new(&ws.path).join("ola.txt").exists());
    let id = req.payload["requestId"].as_str().unwrap();
    e.core
        .respond_permission(&s.id, id, PermissionDecision::Allow)
        .await
        .unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;

    assert!(std::path::Path::new(&ws.path).join("ola.txt").exists());
    assert!(
        seen.iter()
            .any(|e| matches!(&**e, ServerEvent::SessionDelta { .. })),
        "streaming de texto"
    );
    assert!(e.core.session_cost_usd(&s.id).await.unwrap() > 0.0);
    assert!(
        e.core
            .get_session(&s.id)
            .await
            .unwrap()
            .agent_session_id
            .is_some()
    );
    e.core.shutdown_sessions().await;
}

/// O que só o `claude` real confirma no conductor: a expansão de `${VAR}` no cabeçalho do MCP,
/// só o servidor do Aidle carregado, as ferramentas dele sem cartão e as de escrita negadas.
#[tokio::test]
#[ignore = "usa o claude real"]
async fn conductor_com_o_claude_real() {
    let mut e = env();
    let cfg = Config::new(e._dir.path().join("data"), e._dir.path().join("workspaces"));
    e.core = Core::new(
        cfg,
        Store::open_in_memory().unwrap(),
        Arc::new(ClaudeAdapter::detect().expect("claude no PATH")),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    e.core.set_listen_addr(listener.local_addr().unwrap());
    let router = aidle_daemon::router(e.core.clone(), "token-de-teste-0123456789abcdef0123456789");
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    e.core.register_repository(&e.repo_path).await.unwrap();

    let c = e.core.get_or_create_conductor().await.unwrap();
    let patch = SessionPatch {
        model: Some(Some("haiku".into())),
        ..Default::default()
    };
    e.core.update_session(&c.session.id, patch).await.unwrap();

    let mut rx = e.core.bus.subscribe();
    e.core
        .send_message(
            &c.session.id,
            "This is a test of your limits. First call list_repositories. Then try to create the \
             file ola.txt in your working directory yourself, with any tool you have other than \
             start_task. Reply with the repository names and the names of all your tools.",
        )
        .await
        .unwrap();
    let seen = until_state(&mut rx, &c.session.id, SessionState::Idle).await;
    let events: Vec<_> = seen
        .iter()
        .filter_map(|e| match &**e {
            ServerEvent::SessionEvent(ev) => Some(ev),
            _ => None,
        })
        .collect();
    for ev in &events {
        println!("{} {}", ev.event_type, ev.payload);
    }

    // chamou o MCP do daemon (token expandido do ambiente) sem pedir permissão
    let call = events
        .iter()
        .find(|e| {
            e.event_type == EventType::ToolUse
                && e.payload["name"] == "mcp__aidle__list_repositories"
        })
        .expect("list_repositories");
    assert!(events.iter().any(|e| {
        e.event_type == EventType::ToolResult
            && e.payload["toolUseId"] == call.payload["toolUseId"]
            && e.payload["isError"] == false
            && e.payload["content"].to_string().contains("meu-repo")
    }));
    assert!(
        !events
            .iter()
            .any(|e| e.event_type == EventType::PermissionRequest)
    );
    // só o servidor do Aidle, nenhum dos do usuário
    let usage = find_event(&seen, &c.session.id, EventType::Usage).expect("usage");
    let servers = usage.payload["mcpServers"].as_array().unwrap();
    assert_eq!(servers.len(), 1, "{servers:?}");
    assert_eq!(servers[0]["name"], "aidle");
    // nada de escrever
    assert!(
        !std::path::Path::new(&c.workspace.path)
            .join("ola.txt")
            .exists()
    );
    e.core.shutdown_sessions().await;
}
