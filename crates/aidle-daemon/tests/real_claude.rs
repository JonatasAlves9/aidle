// SPDX-License-Identifier: AGPL-3.0-or-later

//! Ponta a ponta com o `claude` real: gasta tokens, então só roda com
//! `cargo test -p aidle-daemon --test real_claude -- --ignored`.

mod common;

use std::sync::Arc;

use aidle_agent::ClaudeAdapter;
use aidle_daemon::{Config, Core, PermissionDecision, ServerEvent};
use aidle_store::{EventType, PermissionMode, SessionPatch, SessionState, Store};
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

/// O que só o `claude` real confirma no envio com aprovação: ele espera a resposta do MCP muito
/// além dos 60 s de um pedido HTTP e dos 2 min em que passaria a chamada para o fundo.
#[tokio::test]
#[ignore = "usa o claude real e leva uns 3 minutos"]
async fn conductor_espera_a_aprovacao_com_o_claude_real() {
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

    let ws = ready_workspace(&e, "solto").await;
    let target = new_session(&e, &ws).await;
    let c = e.core.get_or_create_conductor().await.unwrap();
    for (id, mode) in [
        (&target.id, Some(PermissionMode::Auto)),
        (&c.session.id, None),
    ] {
        let patch = SessionPatch {
            model: Some(Some("haiku".into())),
            permission_mode: mode,
            ..Default::default()
        };
        e.core.update_session(id, patch).await.unwrap();
    }

    let mut rx = e.core.bus.subscribe();
    let ask = format!(
        "Call send_message once with sessionId {} and text \"Reply only: ok\". Then tell me \
         what the tool returned.",
        target.id
    );
    e.core.send_message(&c.session.id, &ask).await.unwrap();
    let seen = until_state(&mut rx, &c.session.id, SessionState::WaitingForUser).await;
    let card = find_event(&seen, &c.session.id, EventType::PermissionRequest).expect("cartão");

    tokio::time::sleep(std::time::Duration::from_secs(150)).await;
    assert!(
        e.core.is_working(&c.session.id),
        "o turno não podia ter acabado"
    );
    let request = card.payload["requestId"].as_str().unwrap();
    e.core
        .respond_permission(&c.session.id, request, PermissionDecision::Allow)
        .await
        .unwrap();
    let seen = until_state(&mut rx, &c.session.id, SessionState::Idle).await;
    let result = find_event(&seen, &c.session.id, EventType::ToolResult).expect("resultado");
    println!("{}", result.payload);
    assert_eq!(result.payload["isError"], false);
    assert!(result.payload.to_string().contains("approvedByUser"));
    e.core.shutdown_sessions().await;
}

/// Um "7" magenta de 16x16: o conductor só sabe o que é olhando a imagem da prévia.
fn seven() -> serde_json::Value {
    let mut rows = vec![".".repeat(16); 16];
    for (y, row) in rows.iter_mut().enumerate() {
        match y {
            2..=3 => *row = format!("...{}...", "m".repeat(10)),
            4..=13 => {
                let x = 11 - (y - 4) / 2;
                *row = format!("{}mm{}", ".".repeat(x), ".".repeat(14 - x));
            }
            _ => {}
        }
    }
    serde_json::json!({"format": "aidle.character/1", "id": "sample", "name": "Sample",
        "size": [16, 16], "palette": {"m": "#ff00ff"},
        "states": {"idle": {"fps": 1, "frames": [rows]}}})
}

/// Um turno inteiro (desenhar demora bem mais que os 30 s de [`until_state`]).
async fn turn(core: &Core, session: &str, message: &str) -> Vec<aidle_store::SessionEvent> {
    let mut rx = core.bus.subscribe();
    core.send_message(session, message).await.unwrap();
    let mut events = vec![];
    tokio::time::timeout(std::time::Duration::from_secs(900), async {
        loop {
            match &*rx.recv().await.unwrap() {
                ServerEvent::SessionEvent(ev) if ev.session_id == session => {
                    let line: String = ev.payload.to_string().chars().take(400).collect();
                    println!("{} {line}", ev.event_type);
                    events.push(ev.clone());
                }
                ServerEvent::SessionUpdated(s)
                    if s.id == session && s.state == SessionState::Idle =>
                {
                    return;
                }
                _ => {}
            }
        }
    })
    .await
    .expect("o turno não terminou");
    events
}

/// O que só o `claude` real confirma no desenho: a imagem da ferramenta chega ao modelo, e o
/// conductor sabe criar um personagem, olhar a prévia e salvar.
#[tokio::test]
#[ignore = "usa o claude real"]
async fn conductor_desenha_um_personagem_com_o_claude_real() {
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
    e.core
        .save_character("sample", seven().to_string().into_bytes())
        .await
        .unwrap();

    let c = e.core.get_or_create_conductor().await.unwrap();
    let patch = SessionPatch {
        model: Some(Some("sonnet".into())),
        ..Default::default()
    };
    e.core.update_session(&c.session.id, patch).await.unwrap();
    let used = |events: &[aidle_store::SessionEvent], tool: &str| {
        events.iter().any(|e| {
            e.event_type == EventType::ToolUse && e.payload["name"] == format!("mcp__aidle__{tool}")
        })
    };

    let seen = turn(
        &e.core,
        &c.session.id,
        "Call preview_character with id \"sample\" and do not call any other tool. Looking only at \
         the image, which digit is drawn, and in what color? Answer in a few words.",
    )
    .await;
    assert!(used(&seen, "preview_character"));
    assert!(!used(&seen, "get_character"));
    let reply = e.core.last_assistant_message(&c.session.id).await.unwrap();
    let reply = reply.unwrap().payload["text"]
        .as_str()
        .unwrap()
        .to_lowercase();
    assert!(reply.contains('7') || reply.contains("seven"), "{reply}");
    assert!(
        ["magenta", "pink", "purple", "fuchsia"]
            .iter()
            .any(|color| reply.contains(color)),
        "{reply}"
    );

    let seen = turn(
        &e.core,
        &c.session.id,
        "Create a simple robot character with a different palette from goatee and save it. Keep \
         it simple: no more than two frames per state. Do not activate it.",
    )
    .await;
    assert!(used(&seen, "preview_character"), "não pediu a prévia");
    assert!(!used(&seen, "set_active_character"));
    let list = e.core.list_characters().await.unwrap();
    let robot = list
        .iter()
        .find(|c| !c.builtin && c.id != "sample")
        .expect("nenhum personagem salvo");
    let saved = e.core.get_character(&robot.id).await.unwrap();
    let saved: serde_json::Value = serde_json::from_str(&saved).unwrap();
    println!("SAVED {saved}");
    let goatee = e.core.get_character("goatee").await.unwrap();
    let goatee: serde_json::Value = serde_json::from_str(&goatee).unwrap();
    assert_ne!(saved["palette"], goatee["palette"]);
    println!("COST {:?}", e.core.session_cost_usd(&c.session.id).await);
    e.core.shutdown_sessions().await;
}
