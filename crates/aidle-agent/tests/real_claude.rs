// SPDX-License-Identifier: AGPL-3.0-or-later

//! Testes de contrato contra o `claude` real. Gastam tokens: rodam só com
//! `cargo test -p aidle-agent -- --ignored` (precisa do `claude` no PATH e autenticado).

use std::time::Duration;

use aidle_agent::*;

async fn until(p: &mut AgentProcess, pred: impl Fn(&AgentEvent) -> bool) -> Vec<AgentEvent> {
    let mut out = vec![];
    loop {
        let ev = tokio::time::timeout(Duration::from_secs(120), p.next_event())
            .await
            .expect("timeout")
            .expect("processo terminou");
        let done = pred(&ev);
        out.push(ev);
        if done {
            return out;
        }
    }
}

fn opts(cwd: &std::path::Path, resume: Option<String>) -> StartOpts {
    StartOpts {
        cwd: cwd.to_path_buf(),
        effort: None,
        model: None,
        permission_mode: AgentPermissionMode::Ask,
        resume,
        partial_messages: true,
        system_prompt: None,
        allowed_tools: vec![],
        disallowed_tools: vec![],
        mcp_config: None,
        env: vec![],
        spool: None,
    }
}

#[tokio::test]
#[ignore = "usa o claude real"]
async fn claude_real_permissao_e_retomada() {
    let adapter = ClaudeAdapter::detect().expect("claude no PATH");
    let dir = tempfile::tempdir().unwrap();

    // 1. pede permissão, permitimos, o arquivo é criado
    let mut p = adapter.start(opts(dir.path(), None)).unwrap();
    p.send("Memorize the code 4242. Then use the Bash tool to run exactly: touch ola.txt . Then reply only: feito").unwrap();
    let evs = until(&mut p, |e| {
        matches!(e, AgentEvent::PermissionRequest { .. })
    })
    .await;
    let AgentEvent::PermissionRequest {
        request_id,
        tool_name,
        ..
    } = evs.last().unwrap().clone()
    else {
        panic!()
    };
    let session_id = evs
        .iter()
        .find_map(|e| match e {
            AgentEvent::Started {
                agent_session_id, ..
            } => Some(agent_session_id.clone()),
            _ => None,
        })
        .expect("init antes do pedido");
    assert_eq!(tool_name, "Bash");
    assert!(
        !dir.path().join("ola.txt").exists(),
        "não pode rodar antes da resposta"
    );
    p.respond_permission(&request_id, PermissionDecision::Allow)
        .unwrap();
    let evs = until(&mut p, |e| matches!(e, AgentEvent::TurnFinished { .. })).await;
    assert!(dir.path().join("ola.txt").exists());
    assert!(evs.iter().any(|e| matches!(
        e,
        AgentEvent::ToolResult {
            is_error: false,
            ..
        }
    )));
    let AgentEvent::TurnFinished {
        ok, turn_cost_usd, ..
    } = evs.last().unwrap()
    else {
        panic!()
    };
    assert!(*ok && *turn_cost_usd > 0.0);

    // 2. mata e retoma em processo novo: lembra do contexto
    p.cancel();
    until(&mut p, |e| matches!(e, AgentEvent::Exited { .. })).await;
    let mut p2 = adapter
        .start(opts(dir.path(), Some(session_id.clone())))
        .unwrap();
    p2.send("What was the code I asked you to memorize? Reply with only the number.")
        .unwrap();
    let evs = until(&mut p2, |e| matches!(e, AgentEvent::TurnFinished { .. })).await;
    let answer: String = evs
        .iter()
        .filter_map(|e| match e {
            AgentEvent::AssistantMessage { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(answer.contains("4242"), "{answer:?}");
    // o custo do 1º turno do processo novo é a linha de base zerada
    let AgentEvent::TurnFinished { turn_cost_usd, .. } = evs.last().unwrap() else {
        panic!()
    };
    assert!(*turn_cost_usd > 0.0 && *turn_cost_usd < 1.0);
    p2.cancel();
}
