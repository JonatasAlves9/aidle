// SPDX-License-Identifier: AGPL-3.0-or-later

//! Testes do adapter do Claude Code contra o agente falso (rodam sem o `claude` real).

use std::time::{Duration, Instant};

use aidle_agent::*;

fn adapter() -> ClaudeAdapter {
    ClaudeAdapter::with_program(env!("CARGO_BIN_EXE_aidle-fake-claude"))
}

fn opts(cwd: &std::path::Path) -> StartOpts {
    StartOpts {
        cwd: cwd.to_path_buf(),
        effort: None,
        model: None,
        permission_mode: AgentPermissionMode::Ask,
        resume: None,
        partial_messages: false,
        system_prompt: None,
        allowed_tools: vec![],
        disallowed_tools: vec![],
        mcp_config: None,
        env: vec![],
        spool: None,
    }
}

/// Lê eventos até `pred` acertar (inclusive), com limite de tempo.
async fn until(p: &mut AgentProcess, pred: impl Fn(&AgentEvent) -> bool) -> Vec<AgentEvent> {
    let mut out = vec![];
    loop {
        let ev = tokio::time::timeout(Duration::from_secs(20), p.next_event())
            .await
            .expect("timeout esperando evento")
            .expect("processo terminou sem o evento esperado");
        let done = pred(&ev);
        out.push(ev);
        if done {
            return out;
        }
    }
}

fn is_turn_end(e: &AgentEvent) -> bool {
    matches!(e, AgentEvent::TurnFinished { .. })
}

fn texts(evs: &[AgentEvent]) -> Vec<String> {
    evs.iter()
        .filter_map(|e| match e {
            AgentEvent::AssistantMessage { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn turno_simples_com_streaming_e_custo_por_turno() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = opts(dir.path());
    o.partial_messages = true;
    let mut p = adapter().start(o).unwrap();

    p.send("echo ola mundo").unwrap();
    let evs = until(&mut p, is_turn_end).await;
    assert!(
        evs.iter()
            .any(|e| matches!(e, AgentEvent::Started { model, .. } if model == "fake-model"))
    );
    let deltas: String = evs
        .iter()
        .filter_map(|e| match e {
            AgentEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(deltas, "echo: ola mundo");
    assert_eq!(texts(&evs), ["echo: ola mundo"]);
    let AgentEvent::TurnFinished {
        ok,
        turn_cost_usd,
        usage,
        ..
    } = evs.last().unwrap()
    else {
        panic!()
    };
    assert!(ok);
    assert!((turn_cost_usd - 0.01).abs() < 1e-9);
    assert_eq!((usage.output_tokens, usage.cache_read_tokens), (7, 100));

    // 2º turno no mesmo processo: o acumulado é 0,02, mas o custo do turno continua 0,01.
    p.send("echo de novo").unwrap();
    let evs = until(&mut p, is_turn_end).await;
    let AgentEvent::TurnFinished { turn_cost_usd, .. } = evs.last().unwrap() else {
        panic!()
    };
    assert!((turn_cost_usd - 0.01).abs() < 1e-9, "{turn_cost_usd}");
}

#[tokio::test]
async fn permissao_permitida_negada_e_sempre() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = adapter().start(opts(dir.path())).unwrap();

    for (decision, expect_error, expect_tool_text) in [
        (
            PermissionDecision::Allow,
            false,
            "ok (input=touch a, regras=0, destino=-)",
        ),
        (
            PermissionDecision::Deny {
                message: Some("nao".into()),
            },
            true,
            "nao",
        ),
        // sempre permitir: regra aplicada e com destino `session`, nunca `localSettings`
        (
            PermissionDecision::AllowAlways,
            false,
            "ok (input=touch a, regras=1, destino=session)",
        ),
    ] {
        p.send("tool touch a").unwrap();
        let evs = until(&mut p, |e| {
            matches!(e, AgentEvent::PermissionRequest { .. })
        })
        .await;
        let AgentEvent::PermissionRequest {
            request_id,
            tool_name,
            input,
            suggestions,
            ..
        } = evs.last().unwrap().clone()
        else {
            panic!()
        };
        assert_eq!(tool_name, "Bash");
        assert_eq!(input["command"], "touch a");
        assert_eq!(suggestions.len(), 2);

        p.respond_permission(&request_id, decision).unwrap();
        let evs = until(&mut p, is_turn_end).await;
        let result = evs.iter().find_map(|e| match e {
            AgentEvent::ToolResult {
                is_error, content, ..
            } => Some((*is_error, content.clone())),
            _ => None,
        });
        assert_eq!(result, Some((expect_error, expect_tool_text.to_string())));

        // responder de novo ao mesmo pedido é erro
        assert!(matches!(
            p.respond_permission(&request_id, PermissionDecision::Allow),
            Err(AgentError::UnknownPermissionRequest(_))
        ));
    }
}

#[tokio::test]
async fn cancelar_mata_o_processo_rapido() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = adapter().start(opts(dir.path())).unwrap();
    p.send("slow").unwrap();
    until(&mut p, |e| matches!(e, AgentEvent::AssistantMessage { .. })).await;

    let t = Instant::now();
    p.cancel();
    let evs = until(&mut p, |e| matches!(e, AgentEvent::Exited { .. })).await;
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    let AgentEvent::Exited { code, .. } = evs.last().unwrap() else {
        panic!()
    };
    assert_ne!(*code, Some(0));
    assert!(p.next_event().await.is_none(), "Exited é o último evento");
    assert!(matches!(p.send("echo x"), Err(AgentError::ProcessGone)));
}

#[tokio::test]
async fn falha_do_processo_traz_codigo_e_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = adapter().start(opts(dir.path())).unwrap();
    p.send("crash").unwrap();
    let evs = until(&mut p, |e| matches!(e, AgentEvent::Exited { .. })).await;
    let AgentEvent::Exited { code, stderr_tail } = evs.last().unwrap() else {
        panic!()
    };
    assert_eq!(*code, Some(2));
    assert!(stderr_tail.contains("boom"), "{stderr_tail:?}");
}

#[tokio::test]
async fn retomar_mantem_o_id_e_passa_as_flags() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = opts(dir.path());
    o.resume = Some("sessao-123".into());
    o.model = Some("claude-opus-5-5".into());
    o.permission_mode = AgentPermissionMode::AcceptEdits;
    let mut p = adapter().start(o).unwrap();
    p.send("args").unwrap();
    let evs = until(&mut p, is_turn_end).await;
    let started = evs.iter().find_map(|e| match e {
        AgentEvent::Started {
            agent_session_id, ..
        } => Some(agent_session_id.clone()),
        _ => None,
    });
    assert_eq!(started.as_deref(), Some("sessao-123"));
    let line = texts(&evs).remove(0);
    for flag in [
        "--resume sessao-123",
        "--model claude-opus-5-5",
        "--permission-mode acceptEdits",
        "--permission-prompt-tool stdio",
        "--output-format stream-json",
    ] {
        assert!(line.contains(flag), "faltou {flag:?} em {line:?}");
    }
    // sessão que não existe: o processo sai e o stderr explica
    let mut o = opts(dir.path());
    o.resume = Some("inexistente-1".into());
    let mut p = adapter().start(o).unwrap();
    p.send("echo oi").unwrap();
    let evs = until(&mut p, |e| matches!(e, AgentEvent::Exited { .. })).await;
    let AgentEvent::Exited { code, stderr_tail } = evs.last().unwrap() else {
        panic!()
    };
    assert_eq!(*code, Some(1));
    assert!(
        stderr_tail.contains("No conversation found"),
        "{stderr_tail:?}"
    );
}

#[test]
fn argumentos_por_modo_e_validacao() {
    let dir = std::path::Path::new(".");
    let mut o = opts(dir);
    for (mode, flag) in [
        (AgentPermissionMode::Ask, "manual"),
        (AgentPermissionMode::Plan, "plan"),
        (AgentPermissionMode::AcceptEdits, "acceptEdits"),
        (AgentPermissionMode::Auto, "auto"),
    ] {
        o.permission_mode = mode;
        let args = ClaudeAdapter::build_args(&o).unwrap();
        let i = args.iter().position(|a| a == "--permission-mode").unwrap();
        assert_eq!(args[i + 1], flag);
        assert!(args.contains(&"--verbose".to_string()));
        assert!(!args.contains(&"--include-partial-messages".to_string()));
    }
    for bad in ["--dangerously-skip-permissions", "a b", "x;y", "", "a\"b"] {
        o.resume = Some(bad.into());
        assert!(
            matches!(
                ClaudeAdapter::build_args(&o),
                Err(AgentError::InvalidArgument(_))
            ),
            "{bad:?}"
        );
    }
    o.resume = None;
    o.model = Some("-x".into());
    assert!(ClaudeAdapter::build_args(&o).is_err());
}

#[tokio::test]
async fn programa_inexistente_falha_ao_iniciar() {
    let dir = tempfile::tempdir().unwrap();
    let r = ClaudeAdapter::with_program("/nao/existe/claude").start(opts(dir.path()));
    assert!(matches!(r, Err(AgentError::Spawn(_))));
}

/// Com supervisor, as variáveis passam por ele até o agente.
#[tokio::test]
async fn variaveis_de_ambiente_chegam_ao_agente_com_e_sem_supervisor() {
    let dir = tempfile::tempdir().unwrap();
    let host = adapter().with_host(env!("CARGO_BIN_EXE_aidle-fake-claude"));
    for (adapter, spool) in [(adapter(), None), (host, Some(dir.path().join("spool")))] {
        let mut o = opts(dir.path());
        o.env = vec![("AIDLE_TESTE".into(), "valor".into())];
        o.spool = spool;
        let mut p = adapter.start(o).unwrap();
        p.send("env AIDLE_TESTE").unwrap();
        let evs = until(&mut p, is_turn_end).await;
        assert_eq!(texts(&evs), ["valor"]);
    }
}
