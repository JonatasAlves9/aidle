// SPDX-License-Identifier: AGPL-3.0-or-later

//! Ponta a ponta com o `claude` real: gasta tokens, então só roda com
//! `cargo test -p aidle-daemon --test real_claude -- --ignored`.

mod common;

use std::sync::Arc;

use aidle_agent::ClaudeAdapter;
use aidle_daemon::{Config, Core, PermissionDecision, ServerEvent};
use aidle_store::{EventType, SessionState, Store};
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
