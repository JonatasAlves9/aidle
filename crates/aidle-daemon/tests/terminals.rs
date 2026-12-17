// SPDX-License-Identifier: AGPL-3.0-or-later

//! Terminais de ponta a ponta, com um shell de verdade.
#![cfg(unix)]

mod common;

use std::sync::Arc;
use std::time::Duration;

use aidle_daemon::{CoreError, NewTerminalRequest, Terminal, TerminalEvent, TerminalKind};
use aidle_store::RepositoryPatch;
use common::*;

fn request(workspace_id: &str, kind: TerminalKind) -> NewTerminalRequest {
    NewTerminalRequest {
        workspace_id: workspace_id.into(),
        kind,
        cols: 80,
        rows: 24,
    }
}

/// Lê até o processo sair; devolve a saída inteira e o código.
async fn until_exit(terminal: &Arc<Terminal>) -> (String, Option<u32>) {
    let (mut out, exit, mut rx) = terminal.attach();
    let code = match exit {
        Some(code) => code,
        None => tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                match rx.recv().await.unwrap() {
                    TerminalEvent::Output(data) => out.extend_from_slice(&data),
                    TerminalEvent::Exit(code) => break code,
                }
            }
        })
        .await
        .expect("o terminal não terminou"),
    };
    (String::from_utf8_lossy(&out).into_owned(), code)
}

#[tokio::test]
async fn run_usa_o_script_o_worktree_e_o_ambiente_do_workspace() {
    let e = env();
    let ws = ready_workspace(&e, "terminal").await;
    let missing = e
        .core
        .create_terminal(request(&ws.id, TerminalKind::Run))
        .await;
    assert!(matches!(missing, Err(CoreError::Conflict(_))));

    let rid = ws.repository_id.clone();
    e.core
        .db(move |s| {
            s.update_repository(
                &rid,
                RepositoryPatch {
                    run_script: Some(Some("echo porta=$PORT; pwd".into())),
                    ..Default::default()
                },
            )
        })
        .await
        .unwrap();
    let run = e
        .core
        .create_terminal(request(&ws.id, TerminalKind::Run))
        .await
        .unwrap();
    let (out, code) = until_exit(&run).await;
    assert_eq!(code, Some(0), "{out}");
    assert!(
        out.contains(&format!("porta={}", ws.port_base.unwrap())),
        "{out}"
    );
    assert!(out.contains("terminal"), "{out}");

    // um `run` novo substitui o anterior
    let again = e
        .core
        .create_terminal(request(&ws.id, TerminalKind::Run))
        .await
        .unwrap();
    let ids: Vec<_> = e
        .core
        .list_terminals(&ws.id)
        .iter()
        .map(|t| t.id.clone())
        .collect();
    assert_eq!(ids, std::slice::from_ref(&again.id));
}

#[tokio::test]
async fn shell_recebe_o_que_se_digita_e_morre_ao_ser_removido() {
    let e = env();
    let ws = ready_workspace(&e, "shell").await;
    let shell = e
        .core
        .create_terminal(request(&ws.id, TerminalKind::Shell))
        .await
        .unwrap();
    shell.write(b"echo aidle-$((40+2)); exit 3\n".to_vec());
    let (out, code) = until_exit(&shell).await;
    assert!(out.contains("aidle-42"), "{out}");
    assert_eq!(code, Some(3), "{out}");

    let other = e
        .core
        .create_terminal(request(&ws.id, TerminalKind::Shell))
        .await
        .unwrap();
    e.core.archive_workspace(&ws.id, true).await.unwrap();
    until_exit(&other).await;
    assert!(e.core.list_terminals(&ws.id).is_empty());
}
