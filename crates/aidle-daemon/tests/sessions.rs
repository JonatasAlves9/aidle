// SPDX-License-Identifier: AGPL-3.0-or-later
mod common;

use aidle_daemon::{CoreError, NewSessionRequest, PermissionDecision, ServerEvent};
use aidle_store::{
    EventType::*, NewWorkspace, PermissionMode, SessionPatch, SessionState, WorkspaceState,
};
use common::*;
use serde_json::json;

#[tokio::test]
async fn so_cria_sessao_em_workspace_pronto() {
    let e = env();
    let repo = e.core.register_repository(&e.repo_path).await.unwrap();
    let rid = repo.id.clone();
    let creating = e
        .core
        .db(move |s| {
            s.create_workspace(NewWorkspace {
                repository_id: rid,
                name: "x".into(),
                branch: "aidle/x".into(),
                base_branch: "main".into(),
                path: "/tmp/x".into(),
                port_base: None,
                title_pending: false,
            })
        })
        .await
        .unwrap();
    assert_eq!(creating.state, WorkspaceState::Creating);
    let r = e
        .core
        .create_session(NewSessionRequest {
            workspace_id: creating.id,
            ..Default::default()
        })
        .await;
    assert!(matches!(r, Err(CoreError::Conflict(_))));
    let r = e
        .core
        .create_session(NewSessionRequest {
            workspace_id: "nada".into(),
            ..Default::default()
        })
        .await;
    assert!(matches!(r, Err(CoreError::NotFound(_))));
}

#[tokio::test]
async fn conversa_grava_eventos_streaming_e_custo() {
    let e = env();
    let ws = ready_workspace(&e, "lisbon").await;
    let s = new_session(&e, &ws).await;
    assert_eq!(
        (s.agent.as_str(), s.state, s.permission_mode),
        ("claude-code", SessionState::Idle, PermissionMode::Ask)
    );

    let mut rx = e.core.bus.subscribe();
    e.core.send_message(&s.id, "echo oi").await.unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;

    assert_eq!(
        event_types(&seen, &s.id),
        [UserMessage, AssistantMessage, Usage]
    );
    // o texto em streaming passa pelo bus, mas não é gravado
    let deltas: String = seen
        .iter()
        .filter_map(|e| match &**e {
            ServerEvent::SessionDelta { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(deltas, "echo: oi");
    assert_eq!(
        e.core
            .list_session_events(&s.id, 0, 100)
            .await
            .unwrap()
            .len(),
        3
    );

    let events = e.core.list_session_events(&s.id, 0, 100).await.unwrap();
    assert_eq!(events[0].payload["text"], "echo oi");
    assert_eq!(events[1].payload["text"], "echo: oi");
    assert_eq!(events[2].payload["outputTokens"], 7);
    let session = e.core.get_session(&s.id).await.unwrap();
    assert!(session.agent_session_id.unwrap().starts_with("fake-"));

    // segundo turno no mesmo processo: o custo da sessão soma as diferenças
    e.core.send_message(&s.id, "echo de novo").await.unwrap();
    until_state(&mut rx, &s.id, SessionState::Idle).await;
    let total = e.core.session_cost_usd(&s.id).await.unwrap();
    assert!((total - 0.02).abs() < 1e-9, "{total}");

    // IDs de evento crescem; `afterId` pagina
    let all = e.core.list_session_events(&s.id, 0, 100).await.unwrap();
    assert!(all.windows(2).all(|w| w[0].id < w[1].id));
    assert_eq!(
        e.core
            .list_session_events(&s.id, all[2].id, 100)
            .await
            .unwrap()
            .len(),
        all.len() - 3
    );

    assert!(matches!(
        e.core.send_message(&s.id, "  ").await,
        Err(CoreError::Invalid(_))
    ));
}

#[tokio::test]
async fn permissao_espera_a_decisao_e_registra_cada_resposta() {
    let e = env();
    let ws = ready_workspace(&e, "kyoto").await;
    let s = new_session(&e, &ws).await;
    let mut rx = e.core.bus.subscribe();

    for (decision, nome, expect_err, tool_text) in [
        (
            PermissionDecision::Allow,
            "allow",
            false,
            "ok (input=touch a, regras=0, destino=-)",
        ),
        (
            PermissionDecision::Deny {
                message: Some("não".into()),
            },
            "deny",
            true,
            "não",
        ),
        (
            PermissionDecision::AllowAlways,
            "always",
            false,
            "ok (input=touch a, regras=1, destino=session)",
        ),
    ] {
        e.core.send_message(&s.id, "tool touch a").await.unwrap();
        let seen = until_state(&mut rx, &s.id, SessionState::WaitingForUser).await;
        let req = find_event(&seen, &s.id, PermissionRequest).expect("pedido gravado");
        assert_eq!(req.payload["toolName"], "Bash");
        assert_eq!(req.payload["input"]["command"], "touch a");
        assert_eq!(req.payload["suggestions"].as_array().unwrap().len(), 2);
        let pending = e.core.pending_permissions(&s.id).await.unwrap();
        assert_eq!(pending.len(), 1);

        // enquanto espera, o turno está aberto
        assert!(matches!(
            e.core.send_message(&s.id, "echo x").await,
            Err(CoreError::Conflict(_))
        ));

        let request_id = req.payload["requestId"].as_str().unwrap().to_string();
        e.core
            .respond_permission(&s.id, &request_id, decision)
            .await
            .unwrap();
        let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;
        assert_eq!(
            event_types(&seen, &s.id),
            [PermissionResolved, ToolResult, AssistantMessage, Usage]
        );
        let resolved = find_event(&seen, &s.id, PermissionResolved).unwrap();
        assert_eq!(
            resolved.payload,
            json!({"requestId": request_id, "decision": nome})
        );
        let result = find_event(&seen, &s.id, ToolResult).unwrap();
        assert_eq!(
            (
                result.payload["isError"].as_bool().unwrap(),
                result.payload["content"].as_str().unwrap()
            ),
            (expect_err, tool_text)
        );
        assert!(e.core.pending_permissions(&s.id).await.unwrap().is_empty());

        // pedido já respondido
        let again = e
            .core
            .respond_permission(&s.id, &request_id, PermissionDecision::Allow)
            .await;
        assert!(matches!(again, Err(CoreError::NotFound(_))));
    }
}

#[tokio::test]
async fn cancelar_no_meio_do_turno_e_retomar_com_resume() {
    let e = env();
    let ws = ready_workspace(&e, "oslo").await;
    let s = new_session(&e, &ws).await;
    let mut rx = e.core.bus.subscribe();

    e.core.send_message(&s.id, "slow").await.unwrap();
    until_state(&mut rx, &s.id, SessionState::Running).await;
    // espera o agente começar a responder
    loop {
        if let ServerEvent::SessionEvent(ev) = &*rx.recv().await.unwrap()
            && ev.event_type == AssistantMessage
        {
            break;
        }
    }
    let agent_id = e
        .core
        .get_session(&s.id)
        .await
        .unwrap()
        .agent_session_id
        .unwrap();

    let t = std::time::Instant::now();
    e.core.cancel_session(&s.id).await.unwrap();
    assert!(t.elapsed() < std::time::Duration::from_secs(5));
    let s2 = e.core.get_session(&s.id).await.unwrap();
    assert_eq!(s2.state, SessionState::Idle);
    let events = e.core.list_session_events(&s.id, 0, 100).await.unwrap();
    let last = events.last().unwrap();
    assert_eq!(
        (last.event_type, last.payload["state"].as_str()),
        (Status, Some("cancelled"))
    );
    // cancelar sem nada rodando é inofensivo
    e.core.cancel_session(&s.id).await.unwrap();

    // a próxima mensagem abre um processo novo com --resume do mesmo id
    let mut rx = e.core.bus.subscribe(); // sem eventos velhos do cancelamento
    e.core.send_message(&s.id, "args").await.unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;
    let reply = find_event(&seen, &s.id, AssistantMessage).unwrap();
    assert!(
        reply.payload["text"]
            .as_str()
            .unwrap()
            .contains(&format!("--resume {agent_id}")),
        "{reply:?}"
    );
}

#[tokio::test]
async fn processo_que_cai_marca_falha_e_a_sessao_se_recupera() {
    let e = env();
    let ws = ready_workspace(&e, "riga").await;
    let s = new_session(&e, &ws).await;
    let mut rx = e.core.bus.subscribe();

    e.core.send_message(&s.id, "crash").await.unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Failed).await;
    let err = find_event(&seen, &s.id, Error).expect("evento de erro");
    let msg = err.payload["message"].as_str().unwrap();
    assert!(msg.contains("code 2") && msg.contains("boom"), "{msg}");

    e.core.send_message(&s.id, "echo voltei").await.unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;
    assert_eq!(
        find_event(&seen, &s.id, AssistantMessage).unwrap().payload["text"],
        "echo: voltei"
    );
}

#[tokio::test]
async fn mensagem_enviada_assim_que_falha_nao_se_perde() {
    let e = env();
    let ws = ready_workspace(&e, "turin").await;
    let s = new_session(&e, &ws).await;
    for i in 0..15 {
        let mut rx = e.core.bus.subscribe();
        e.core.send_message(&s.id, "crash").await.unwrap();
        until_state(&mut rx, &s.id, SessionState::Failed).await;
        // sem pausa: quem reage ao `failed` já pode enviar
        let mut rx = e.core.bus.subscribe();
        e.core.send_message(&s.id, "echo vivo").await.unwrap();
        let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;
        let reply = find_event(&seen, &s.id, AssistantMessage);
        assert_eq!(reply.unwrap().payload["text"], "echo: vivo", "iteração {i}");
    }
}

#[tokio::test]
async fn retomada_impossivel_esquece_a_conversa_antiga() {
    let e = env();
    let ws = ready_workspace(&e, "lima").await;
    let s = new_session(&e, &ws).await;
    let sid = s.id.clone();
    e.core
        .db(move |st| st.set_agent_session_id(&sid, "inexistente-1"))
        .await
        .unwrap();
    let mut rx = e.core.bus.subscribe();

    e.core.send_message(&s.id, "echo oi").await.unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Failed).await;
    let msg = find_event(&seen, &s.id, Error).unwrap().payload["message"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        msg.contains("No conversation found") && msg.contains("could not be resumed"),
        "{msg}"
    );
    assert_eq!(
        e.core.get_session(&s.id).await.unwrap().agent_session_id,
        None
    );

    e.core.send_message(&s.id, "echo oi").await.unwrap();
    until_state(&mut rx, &s.id, SessionState::Idle).await;
}

#[tokio::test]
async fn dois_workspaces_com_agentes_em_paralelo() {
    let e = env();
    let (w1, w2) = (
        ready_workspace(&e, "denver").await,
        ready_workspace(&e, "zagreb").await,
    );
    let (s1, s2) = (new_session(&e, &w1).await, new_session(&e, &w2).await);
    let mut rx = e.core.bus.subscribe();

    e.core.send_message(&s1.id, "tool touch um").await.unwrap();
    e.core
        .send_message(&s2.id, "tool touch dois")
        .await
        .unwrap();

    // os dois ficam esperando você ao mesmo tempo
    let (mut waiting1, mut waiting2) = (false, false);
    while !(waiting1 && waiting2) {
        if let ServerEvent::SessionUpdated(s) =
            &*tokio::time::timeout(std::time::Duration::from_secs(30), rx.recv())
                .await
                .unwrap()
                .unwrap()
            && s.state == SessionState::WaitingForUser
        {
            waiting1 |= s.id == s1.id;
            waiting2 |= s.id == s2.id;
        }
    }
    let (p1, p2) = (
        e.core.pending_permissions(&s1.id).await.unwrap(),
        e.core.pending_permissions(&s2.id).await.unwrap(),
    );
    assert_eq!(p1[0].payload["input"]["command"], "touch um");
    assert_eq!(p2[0].payload["input"]["command"], "touch dois");

    // respondem em ordem trocada, e cada agente segue o seu caminho
    e.core
        .respond_permission(
            &s2.id,
            p2[0].payload["requestId"].as_str().unwrap(),
            PermissionDecision::Allow,
        )
        .await
        .unwrap();
    e.core
        .respond_permission(
            &s1.id,
            p1[0].payload["requestId"].as_str().unwrap(),
            PermissionDecision::Deny { message: None },
        )
        .await
        .unwrap();
    let (mut idle1, mut idle2) = (false, false);
    while !(idle1 && idle2) {
        if let ServerEvent::SessionUpdated(s) =
            &*tokio::time::timeout(std::time::Duration::from_secs(30), rx.recv())
                .await
                .unwrap()
                .unwrap()
            && s.state == SessionState::Idle
        {
            idle1 |= s.id == s1.id;
            idle2 |= s.id == s2.id;
        }
    }
    let r1 = e.core.list_session_events(&s1.id, 0, 100).await.unwrap();
    let r2 = e.core.list_session_events(&s2.id, 0, 100).await.unwrap();
    assert!(
        r1.iter()
            .any(|ev| ev.event_type == ToolResult && ev.payload["isError"] == true)
    );
    assert!(
        r2.iter()
            .any(|ev| ev.event_type == ToolResult && ev.payload["isError"] == false)
    );
}

#[tokio::test]
async fn trocar_no_meio_do_turno_vai_ao_processo_vivo_e_entre_turnos_ao_novo() {
    let e = env();
    let ws = ready_workspace(&e, "porto").await;
    let s = new_session(&e, &ws).await;
    let mut rx = e.core.bus.subscribe();

    e.core.send_message(&s.id, "tool x").await.unwrap();
    until_state(&mut rx, &s.id, SessionState::WaitingForUser).await;
    let during = e
        .core
        .update_session(
            &s.id,
            SessionPatch {
                model: Some(Some("claude-y".into())),
                effort: Some(Some("low".into())),
                permission_mode: Some(PermissionMode::Plan),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(during.state, SessionState::WaitingForUser);
    // o título pode mudar a qualquer hora
    let t = e
        .core
        .update_session(
            &s.id,
            SessionPatch {
                title: Some(Some("Refactor".into())),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(t.title.as_deref(), Some("Refactor"));

    let req = e.core.pending_permissions(&s.id).await.unwrap().remove(0);
    e.core
        .respond_permission(
            &s.id,
            req.payload["requestId"].as_str().unwrap(),
            PermissionDecision::Allow,
        )
        .await
        .unwrap();
    until_state(&mut rx, &s.id, SessionState::Idle).await;

    // o mesmo processo recebeu as três trocas
    let mut rx = e.core.bus.subscribe();
    e.core.send_message(&s.id, "controls").await.unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;
    let got = find_event(&seen, &s.id, AssistantMessage).unwrap().payload["text"].to_string();
    for want in ["claude-y", "effortLevel", "set_permission_mode"] {
        assert!(got.contains(want), "{got}");
    }

    let u = e
        .core
        .update_session(
            &s.id,
            SessionPatch {
                model: Some(Some("claude-x".into())),
                permission_mode: Some(PermissionMode::AcceptEdits),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (u.model.as_deref(), u.permission_mode),
        (Some("claude-x"), PermissionMode::AcceptEdits)
    );
    let mut rx = e.core.bus.subscribe(); // sem eventos velhos do turno anterior
    e.core.send_message(&s.id, "args").await.unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;
    let line = find_event(&seen, &s.id, AssistantMessage).unwrap().payload["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        line.contains("--model claude-x") && line.contains("--permission-mode acceptEdits"),
        "{line}"
    );

    // voltar ao padrão no meio de um turno reabre o processo antes da próxima mensagem
    let mut rx = e.core.bus.subscribe();
    e.core.send_message(&s.id, "tool z").await.unwrap();
    until_state(&mut rx, &s.id, SessionState::WaitingForUser).await;
    let reset = SessionPatch {
        model: Some(None),
        ..Default::default()
    };
    e.core.update_session(&s.id, reset).await.unwrap();
    let req = e.core.pending_permissions(&s.id).await.unwrap().remove(0);
    let request_id = req.payload["requestId"].as_str().unwrap();
    e.core
        .respond_permission(&s.id, request_id, PermissionDecision::Allow)
        .await
        .unwrap();
    until_state(&mut rx, &s.id, SessionState::Idle).await;
    let mut rx = e.core.bus.subscribe();
    e.core.send_message(&s.id, "args").await.unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;
    let line = find_event(&seen, &s.id, AssistantMessage).unwrap().payload["text"].to_string();
    assert!(!line.contains("--model"), "{line}");
}

#[tokio::test]
async fn arquivar_workspace_encerra_os_agentes_antes_de_remover_o_worktree() {
    let e = env();
    let ws = ready_workspace(&e, "quito").await;
    let s = new_session(&e, &ws).await;
    let mut rx = e.core.bus.subscribe();
    e.core.send_message(&s.id, "slow").await.unwrap();
    until_state(&mut rx, &s.id, SessionState::Running).await;

    let out = e.core.archive_workspace(&ws.id, false).await.unwrap();
    assert_eq!(out.workspace.state, WorkspaceState::Archived);
    assert!(!std::path::Path::new(&ws.path).exists());
    assert_eq!(
        e.core.get_session(&s.id).await.unwrap().state,
        SessionState::Archived
    );
    assert!(matches!(
        e.core.send_message(&s.id, "echo x").await,
        Err(CoreError::Conflict(_))
    ));
}

#[tokio::test]
async fn reconciliacao_expira_pedidos_e_marca_a_interrupcao() {
    let e = env();
    let ws = ready_workspace(&e, "hanoi").await;
    let s = new_session(&e, &ws).await;
    // estado que um daemon morto deixaria para trás: esperando uma permissão
    let sid = s.id.clone();
    e.core
        .db(move |st| {
            st.append_event(
                &sid,
                PermissionRequest,
                &json!({"requestId": "r9", "toolName": "Bash"}),
            )?;
            st.set_session_state(&sid, SessionState::WaitingForUser)
        })
        .await
        .unwrap();

    assert_eq!(e.core.reconcile_sessions().await.unwrap(), 1);
    assert_eq!(
        e.core.get_session(&s.id).await.unwrap().state,
        SessionState::Idle
    );
    assert!(e.core.pending_permissions(&s.id).await.unwrap().is_empty());
    let events = e.core.list_session_events(&s.id, 0, 100).await.unwrap();
    assert_eq!(
        events[1].payload,
        json!({"requestId": "r9", "decision": "expired"})
    );
    assert_eq!(events[2].payload["state"], "interrupted");
    // e a sessão continua utilizável
    let mut rx = e.core.bus.subscribe();
    e.core.send_message(&s.id, "echo oi").await.unwrap();
    until_state(&mut rx, &s.id, SessionState::Idle).await;
}

#[tokio::test]
async fn desligar_encerra_todos_os_agentes() {
    let e = env();
    let ws = ready_workspace(&e, "perth").await;
    let s = new_session(&e, &ws).await;
    let mut rx = e.core.bus.subscribe();
    e.core.send_message(&s.id, "slow").await.unwrap();
    until_state(&mut rx, &s.id, SessionState::Running).await;
    let t = std::time::Instant::now();
    e.core.shutdown_sessions().await;
    assert!(t.elapsed() < std::time::Duration::from_secs(5));
    assert!(e.core.live_count() == 0);
}

/// Espera o pedido de permissão e devolve o `requestId`.
async fn pending_request(
    rx: &mut tokio::sync::broadcast::Receiver<std::sync::Arc<ServerEvent>>,
) -> String {
    loop {
        if let ServerEvent::SessionEvent(ev) = &*rx.recv().await.unwrap()
            && ev.event_type == PermissionRequest
        {
            return ev.payload["requestId"].as_str().unwrap().to_string();
        }
    }
}

#[tokio::test]
async fn responde_pergunta_do_agente() {
    let e = env();
    let ws = ready_workspace(&e, "oslo").await;
    let s = new_session(&e, &ws).await;
    let mut rx = e.core.bus.subscribe();
    e.core.send_message(&s.id, "ask").await.unwrap();
    let request = pending_request(&mut rx).await;

    let answers = [("Qual cor?".to_string(), "Azul".to_string())].into();
    e.core
        .respond_permission(&s.id, &request, PermissionDecision::Answer { answers })
        .await
        .unwrap();
    until_state(&mut rx, &s.id, SessionState::Idle).await;

    let events = e.core.list_session_events(&s.id, 0, 100).await.unwrap();
    let resolved = events
        .iter()
        .find(|ev| ev.event_type == PermissionResolved)
        .unwrap();
    assert_eq!(resolved.payload["decision"], "allow");
    assert_eq!(resolved.payload["answers"], json!({"Qual cor?": "Azul"}));
    let reply = events
        .iter()
        .rfind(|ev| ev.event_type == AssistantMessage)
        .unwrap();
    assert_eq!(reply.payload["text"], r#"respostas: {"Qual cor?":"Azul"}"#);
}

#[tokio::test]
async fn aprovar_plano_tira_a_sessao_do_modo_plan() {
    let e = env();
    let ws = ready_workspace(&e, "porto").await;
    let s = e
        .core
        .create_session(NewSessionRequest {
            workspace_id: ws.id.clone(),
            permission_mode: Some(PermissionMode::Plan),
            ..Default::default()
        })
        .await
        .unwrap();
    let mut rx = e.core.bus.subscribe();
    e.core.send_message(&s.id, "plan").await.unwrap();
    let request = pending_request(&mut rx).await;
    e.core
        .respond_permission(&s.id, &request, PermissionDecision::Allow)
        .await
        .unwrap();
    until_state(&mut rx, &s.id, SessionState::Idle).await;
    let s = e.core.get_session(&s.id).await.unwrap();
    assert_eq!(s.permission_mode, PermissionMode::Ask);
}

#[tokio::test]
async fn parar_no_meio_da_resposta_guarda_o_que_ja_chegou() {
    let e = env();
    let ws = ready_workspace(&e, "quito").await;
    let s = new_session(&e, &ws).await;
    let mut rx = e.core.bus.subscribe();
    e.core.send_message(&s.id, "partial").await.unwrap();
    // espera os três pedaços
    let mut text = String::new();
    while text != "metade da resposta" {
        if let ServerEvent::SessionDelta { text: t, .. } = &*rx.recv().await.unwrap() {
            text.push_str(t);
        }
    }
    e.core.cancel_session(&s.id).await.unwrap();

    let events = e.core.list_session_events(&s.id, 0, 100).await.unwrap();
    let types: Vec<_> = events.iter().map(|ev| ev.event_type).collect();
    assert_eq!(types, [UserMessage, AssistantMessage, Status]);
    assert_eq!(events[1].payload["text"], "metade da resposta");
}

#[tokio::test]
async fn excluir_sessao_apaga_a_conversa_e_encerra_o_agente() {
    let e = env();
    let ws = ready_workspace(&e, "recife").await;
    let keep = new_session(&e, &ws).await;
    let gone = new_session(&e, &ws).await;
    let mut rx = e.core.bus.subscribe();
    e.core.send_message(&keep.id, "echo fica").await.unwrap();
    until_state(&mut rx, &keep.id, SessionState::Idle).await;
    e.core.send_message(&gone.id, "slow").await.unwrap();

    e.core.delete_session(&gone.id).await.unwrap();
    assert!(matches!(
        e.core.get_session(&gone.id).await,
        Err(CoreError::NotFound(_))
    ));
    let events = e.core.list_session_events(&gone.id, 0, 100).await.unwrap();
    assert!(events.is_empty());
    let events = e.core.list_session_events(&keep.id, 0, 100).await.unwrap();
    assert!(!events.is_empty());
    assert!(matches!(
        e.core.delete_session(&gone.id).await,
        Err(CoreError::NotFound(_))
    ));
}

#[tokio::test]
async fn uso_do_turno_traz_contexto_e_limites_e_o_esforco_e_validado() {
    let e = env();
    let ws = ready_workspace(&e, "contexto").await;
    let bad = e
        .core
        .create_session(NewSessionRequest {
            workspace_id: ws.id.clone(),
            effort: Some("turbo".into()),
            ..Default::default()
        })
        .await;
    assert!(matches!(bad, Err(CoreError::Invalid(_))), "{bad:?}");

    let session = e
        .core
        .create_session(NewSessionRequest {
            workspace_id: ws.id.clone(),
            effort: Some("high".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(session.effort.as_deref(), Some("high"));
    let mut rx = e.core.bus.subscribe();
    e.core.send_message(&session.id, "echo oi").await.unwrap();
    let seen = until_state(&mut rx, &session.id, SessionState::Idle).await;
    let usage = find_event(&seen, &session.id, Usage).unwrap();
    assert_eq!(usage.payload["contextWindow"], 200_000);
    assert_eq!(usage.payload["limits"]["fiveHour"], 0.25);
    assert_eq!(usage.payload["limits"]["sevenDay"], 0.5);
}

#[tokio::test]
async fn compactar_e_limpar_ficam_na_conversa_e_limpar_troca_o_id_de_retomada() {
    let e = env();
    let ws = ready_workspace(&e, "contexto").await;
    let s = new_session(&e, &ws).await;
    let mut rx = e.core.bus.subscribe();

    e.core.send_message(&s.id, "/compact").await.unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;
    let compacted = find_event(&seen, &s.id, Context).expect("aviso de compactação");
    assert_eq!(
        compacted.payload,
        json!({"kind": "compacted", "automatic": false, "preTokens": 1000, "postTokens": 200})
    );
    let before = e.core.get_session(&s.id).await.unwrap().agent_session_id;

    e.core.send_message(&s.id, "/clear").await.unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;
    let cleared = find_event(&seen, &s.id, Context).expect("aviso de limpeza");
    assert_eq!(cleared.payload, json!({"kind": "cleared"}));
    let after = e.core.get_session(&s.id).await.unwrap().agent_session_id;
    assert_eq!(after, before.map(|id| format!("{id}-cleared")));
    e.core.shutdown_sessions().await;
}

#[tokio::test]
async fn workspace_sem_nome_ganha_titulo_da_primeira_mensagem() {
    let e = env();
    let repo = e.core.register_repository(&e.repo_path).await.unwrap();
    let mut rx = e.core.bus.subscribe();
    let auto = e
        .core
        .create_workspace(aidle_daemon::NewWorkspaceRequest {
            repository_id: repo.id.clone(),
            ..Default::default()
        })
        .await
        .unwrap();
    wait_workspace(&mut rx, &auto.id, &[WorkspaceState::Ready]).await;
    assert!(auto.title.is_none());
    let s = new_session(&e, &auto).await;
    e.core
        .send_message(&s.id, "Corrigir o redirecionamento do login\nmais detalhes")
        .await
        .unwrap();
    until_state(&mut rx, &s.id, SessionState::Idle).await;
    let w = e.core.get_workspace(&auto.id).await.unwrap();
    assert_eq!(
        w.title.as_deref(),
        Some("Corrigir o redirecionamento do login")
    );
    assert_eq!(w.name, auto.name);

    // a segunda mensagem não troca o título
    for _ in 0..50 {
        match e.core.send_message(&s.id, "echo outra coisa").await {
            Err(CoreError::Conflict(_)) => {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await
            }
            r => {
                r.unwrap();
                break;
            }
        }
    }
    until_state(&mut rx, &s.id, SessionState::Idle).await;
    let w = e.core.get_workspace(&auto.id).await.unwrap();
    assert_eq!(
        w.title.as_deref(),
        Some("Corrigir o redirecionamento do login")
    );

    // quem deu nome não ganha título
    let named = ready_workspace(&e, "lisbon").await;
    let s = new_session(&e, &named).await;
    e.core.send_message(&s.id, "echo oi").await.unwrap();
    until_state(&mut rx, &s.id, SessionState::Idle).await;
    assert!(
        e.core
            .get_workspace(&named.id)
            .await
            .unwrap()
            .title
            .is_none()
    );
}

#[tokio::test]
async fn guardrails_aprovam_leitura_e_recusam_o_perigoso_sem_cartao() {
    let e = env();
    let ws = ready_workspace(&e, "lima").await;
    let s = new_session(&e, &ws).await;
    let mut rx = e.core.bus.subscribe();

    // leitura simples: segue sozinha, deixando só o registro da decisão
    e.core.send_message(&s.id, "tool ls").await.unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;
    assert!(find_event(&seen, &s.id, PermissionRequest).is_none());
    let resolved = find_event(&seen, &s.id, PermissionResolved).expect("decisão registrada");
    assert_eq!(resolved.payload["decision"], "allow");
    assert_eq!(resolved.payload["auto"], true);
    assert_eq!(resolved.payload["rule"], "read-only command");
    let result = find_event(&seen, &s.id, ToolResult).unwrap();
    assert_eq!(result.payload["isError"], false);

    // perigoso: o agente recebe a recusa com o motivo
    e.core.send_message(&s.id, "tool sudo ls").await.unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;
    assert!(find_event(&seen, &s.id, PermissionRequest).is_none());
    let resolved = find_event(&seen, &s.id, PermissionResolved).expect("decisão registrada");
    assert_eq!(resolved.payload["decision"], "deny");
    assert_eq!(resolved.payload["auto"], true);
    let result = find_event(&seen, &s.id, ToolResult).unwrap();
    assert_eq!(result.payload["isError"], true);
    assert!(
        result.payload["content"]
            .as_str()
            .unwrap()
            .contains("Blocked by Aidle guardrails")
    );

    // o que não é nem uma coisa nem outra continua pedindo
    e.core.send_message(&s.id, "tool touch a").await.unwrap();
    until_state(&mut rx, &s.id, SessionState::WaitingForUser).await;
    assert_eq!(e.core.pending_permissions(&s.id).await.unwrap().len(), 1);
}

#[tokio::test]
async fn memoria_do_repositorio_entra_so_na_primeira_mensagem_e_so_se_ligada() {
    use aidle_store::RepositoryPatch;

    let e = env();
    let old = ready_workspace(&e, "velho").await;
    let s_old = new_session(&e, &old).await;
    let mut rx = e.core.bus.subscribe();
    e.core
        .send_message(&s_old.id, "The checkout rounding bug lives in cart.js")
        .await
        .unwrap();
    until_state(&mut rx, &s_old.id, SessionState::Idle).await;

    let now = ready_workspace(&e, "novo").await;
    let ask = "args checkout rounding";

    // desligada (o padrão): nada é injetado nem registrado
    let s = new_session(&e, &now).await;
    let mut rx = e.core.bus.subscribe(); // sem os eventos da criação
    e.core.send_message(&s.id, ask).await.unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;
    assert!(find_event(&seen, &s.id, Context).is_none());
    let args = find_event(&seen, &s.id, AssistantMessage).unwrap();
    assert!(
        !args.payload["text"]
            .as_str()
            .unwrap()
            .contains("Background")
    );

    // ligada: a conversa nova recebe os trechos e uma nota diz o que entrou
    e.core
        .update_repository(
            &now.repository_id,
            RepositoryPatch {
                memory: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let s = new_session(&e, &now).await;
    let mut rx = e.core.bus.subscribe(); // sem os eventos da criação
    e.core.send_message(&s.id, ask).await.unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;
    let note = find_event(&seen, &s.id, Context).expect("nota da memória");
    assert_eq!(note.payload["kind"], "memory");
    let used = note.payload["notes"].as_array().unwrap();
    assert!(!used.is_empty() && used.len() <= 3);
    assert!(used.iter().all(|n| n["sessionId"] != s.id));
    let from_old = used.iter().find(|n| n["sessionId"] == s_old.id);
    assert_eq!(from_old.expect("a conversa antiga")["workspace"], "velho");
    let args = find_event(&seen, &s.id, AssistantMessage).unwrap();
    let args = args.payload["text"].as_str().unwrap();
    assert!(
        args.contains("Background from earlier conversations"),
        "{args}"
    );
    assert!(args.contains("cart.js"), "{args}");

    // a segunda mensagem da mesma conversa não busca de novo
    let mut rx = e.core.bus.subscribe();
    e.core
        .send_message(&s.id, "args checkout rounding again")
        .await
        .unwrap();
    let seen = until_state(&mut rx, &s.id, SessionState::Idle).await;
    assert!(find_event(&seen, &s.id, Context).is_none());
}
