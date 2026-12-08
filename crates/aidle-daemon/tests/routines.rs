// SPDX-License-Identifier: AGPL-3.0-or-later
mod common;

use std::time::Duration;

use aidle_daemon::{CoreError, PermissionDecision, RoutineInput};
use aidle_store::{
    EventType, PermissionMode, RoutineMode, RoutineRun, SessionState, WorkspaceState,
};
use common::*;

fn input(prompt: &str) -> RoutineInput {
    RoutineInput {
        name: "PRs para revisar".into(),
        prompt: prompt.into(),
        repository_id: None,
        time: "08:00".into(),
        days: (0..7).collect(),
        mode: RoutineMode::Confirm,
        model: None,
        enabled: true,
        allowed_rules: None,
    }
}

/// Espera a última execução da rotina satisfazer `done`.
async fn wait_run(e: &Env, routine: &str, done: impl Fn(&RoutineRun) -> bool) -> RoutineRun {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let run = e
                .core
                .list_routine_runs(routine)
                .await
                .unwrap()
                .into_iter()
                .next();
            if let Some(run) = run.filter(&done) {
                return run;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("timeout esperando a execução")
}

/// Espera o turno de uma execução (que não seja `skip`) terminar. Só `Idle` não basta:
/// a sessão nasce assim, antes de o agente começar a responder.
async fn wait_turn(e: &Env, routine: &str, skip: Option<&str>) -> RoutineRun {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let run = wait_run(e, routine, |r| {
                Some(r.id.as_str()) != skip && r.session_state == Some(SessionState::Idle)
            })
            .await;
            let events = e
                .core
                .list_session_events(run.session_id.as_deref().unwrap(), 0, 100)
                .await
                .unwrap();
            if events.iter().any(|ev| ev.event_type == EventType::Usage) {
                return run;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("timeout esperando o turno")
}

async fn reply(e: &Env, run: &RoutineRun) -> String {
    let events = e
        .core
        .list_session_events(run.session_id.as_deref().unwrap(), 0, 100)
        .await
        .unwrap();
    events
        .iter()
        .rev()
        .find(|ev| ev.event_type == EventType::AssistantMessage)
        .expect("sem resposta")
        .payload["text"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn sem_repositorio_roda_num_repositorio_vazio() {
    let e = env();
    let r = e.core.create_routine(input("echo oi")).await.unwrap();
    assert!(r.next_run_at.is_some());

    e.core.run_routine(&r.id).await.unwrap();
    let run = wait_turn(&e, &r.id, None).await;
    assert_eq!(reply(&e, &run).await, "echo: oi");

    let ws = e
        .core
        .get_workspace(run.workspace_id.as_deref().unwrap())
        .await
        .unwrap();
    let repo = e.core.get_repository(&ws.repository_id).await.unwrap();
    assert_eq!(repo.name, "Routines");
    assert!(ws.name.starts_with("prs-para-revisar-"));
    let session = e
        .core
        .get_session(run.session_id.as_deref().unwrap())
        .await
        .unwrap();
    assert_eq!(session.permission_mode, PermissionMode::Ask);
    assert_eq!(session.title.as_deref(), Some("PRs para revisar"));

    // uma segunda execução reaproveita o repositório
    e.core.run_routine(&r.id).await.unwrap();
    wait_turn(&e, &r.id, Some(&run.id)).await;
    assert_eq!(e.core.list_repositories().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_sessao_leva_as_instrucoes_do_modo() {
    let e = env();
    let repo = e.core.register_repository(&e.repo_path).await.unwrap();
    let mut spec = input("args");
    spec.repository_id = Some(repo.id.clone());
    spec.mode = RoutineMode::Auto;
    spec.allowed_rules = Some(vec!["Bash(gh pr list:*)".into()]);
    let r = e.core.create_routine(spec).await.unwrap();

    e.core.run_routine(&r.id).await.unwrap();
    let run = wait_turn(&e, &r.id, None).await;
    let args = reply(&e, &run).await;
    assert!(args.contains("--permission-mode acceptEdits"), "{args}");
    assert!(args.contains("Carry out the task"), "{args}");
    assert!(
        args.contains(r#"{"permissions":{"allow":["Bash(gh pr list:*)"]}}"#),
        "{args}"
    );

    // o repositório fica preso enquanto a rotina o usa
    let r = e.core.delete_repository(&repo.id).await;
    assert!(matches!(r, Err(CoreError::Conflict(_))), "{r:?}");
}

#[tokio::test]
async fn sem_nada_a_fazer_arquiva_e_apaga_a_branch() {
    let e = env();
    let repo = e.core.register_repository(&e.repo_path).await.unwrap();
    let mut spec = input("echo nada novo [nothing-to-do]");
    spec.repository_id = Some(repo.id);
    let r = e.core.create_routine(spec).await.unwrap();

    e.core.run_routine(&r.id).await.unwrap();
    let run = wait_run(&e, &r.id, |x| {
        x.workspace_state == Some(WorkspaceState::Archived)
    })
    .await;
    assert!(run.quiet);
    assert_eq!(run.reply.as_deref(), Some("echo: nada novo"));
    let branch = format!("aidle/{}", run.workspace_name.unwrap());
    // a branch some logo depois de o workspace ser arquivado
    tokio::time::timeout(Duration::from_secs(10), async {
        while e
            .core
            .git
            .branch_exists(&e.repo_path, &branch)
            .await
            .unwrap()
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("a branch ficou");
}

#[tokio::test]
async fn permitir_sempre_vale_para_as_proximas_execucoes() {
    let e = env();
    let r = e
        .core
        .create_routine(input("tool gh pr list"))
        .await
        .unwrap();
    e.core.run_routine(&r.id).await.unwrap();
    let run = wait_run(&e, &r.id, |x| {
        x.session_state == Some(SessionState::WaitingForUser)
    })
    .await;

    // esperando o usuário, não começa outra
    let again = e.core.run_routine(&r.id).await;
    assert!(matches!(again, Err(CoreError::Conflict(_))), "{again:?}");

    let sid = run.session_id.clone().unwrap();
    let request = e.core.pending_permissions(&sid).await.unwrap().remove(0);
    e.core
        .respond_permission(
            &sid,
            request.payload["requestId"].as_str().unwrap(),
            PermissionDecision::AllowAlways,
        )
        .await
        .unwrap();
    wait_turn(&e, &r.id, None).await;
    let (routine, _) = e.core.list_routines().await.unwrap().remove(0);
    assert_eq!(routine.allowed_rules, ["Bash(gh pr list)"]);
}

#[tokio::test]
async fn horario_vencido_roda_uma_vez_so() {
    let e = env();
    let r = e.core.create_routine(input("echo oi")).await.unwrap();
    let due = r.next_run_at.unwrap();

    assert_eq!(e.core.run_due_routines(due - 1).await.unwrap(), 0);
    // três dias depois, como numa máquina que ficou desligada
    let now = due + 3 * 24 * 60 * 60 * 1000;
    assert_eq!(e.core.run_due_routines(now).await.unwrap(), 1);
    assert_eq!(e.core.run_due_routines(now).await.unwrap(), 0);
    let run = wait_turn(&e, &r.id, None).await;
    assert!(run.late);
    let (routine, _) = e.core.list_routines().await.unwrap().remove(0);
    assert!(routine.next_run_at.unwrap() > now);
}

#[tokio::test]
async fn pausada_nao_roda_e_entrada_invalida_e_recusada() {
    let e = env();
    let mut paused = input("echo oi");
    paused.enabled = false;
    let r = e.core.create_routine(paused).await.unwrap();
    assert_eq!(r.next_run_at, None);
    assert_eq!(e.core.run_due_routines(i64::MAX / 2).await.unwrap(), 0);

    for bad in [
        RoutineInput {
            time: "25:00".into(),
            ..input("x")
        },
        RoutineInput {
            days: vec![],
            ..input("x")
        },
        RoutineInput {
            days: vec![7],
            ..input("x")
        },
        input("   "),
    ] {
        let r = e.core.create_routine(bad).await;
        assert!(matches!(r, Err(CoreError::Invalid(_))), "{r:?}");
    }
    e.core.delete_routine(&r.id).await.unwrap();
    assert!(e.core.list_routines().await.unwrap().is_empty());
}
