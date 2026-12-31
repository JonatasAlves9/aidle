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
        name: None,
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

fn named(workspace_id: &str, name: &str) -> NewTerminalRequest {
    NewTerminalRequest {
        name: Some(name.into()),
        ..request(workspace_id, TerminalKind::Script)
    }
}

#[tokio::test]
async fn scripts_com_nome_rodam_pelo_nome_e_so_o_mesmo_nome_se_substitui() {
    use aidle_store::NamedScript;

    let e = env();
    let ws = ready_workspace(&e, "nomes").await;

    // sem nome, ou com um nome que não existe, não roda nada
    let r = e
        .core
        .create_terminal(request(&ws.id, TerminalKind::Script))
        .await;
    assert!(matches!(r, Err(CoreError::Invalid(_))));
    let r = e.core.create_terminal(named(&ws.id, "Install app")).await;
    assert!(matches!(r, Err(CoreError::Conflict(_))));

    let scripts = |list: &[(&str, &str)]| RepositoryPatch {
        named_scripts: Some(
            list.iter()
                .map(|(n, c)| NamedScript {
                    name: (*n).into(),
                    command: (*c).into(),
                })
                .collect(),
        ),
        ..Default::default()
    };
    e.core
        .update_repository(
            &ws.repository_id,
            scripts(&[
                ("  Install app ", "echo instalando em $PWD"),
                ("Lint", "echo lint-ok"),
            ]),
        )
        .await
        .unwrap();

    // o nome vale sem diferença de maiúscula, e a aba leva o nome como foi salvo
    let install = e
        .core
        .create_terminal(named(&ws.id, "install APP"))
        .await
        .unwrap();
    assert_eq!(install.name.as_deref(), Some("Install app"));
    let (out, code) = until_exit(&install).await;
    assert_eq!(code, Some(0), "{out}");
    assert!(
        out.contains("instalando em") && out.contains("nomes"),
        "{out}"
    );

    let lint = e.core.create_terminal(named(&ws.id, "Lint")).await.unwrap();
    assert_eq!(until_exit(&lint).await.1, Some(0));
    // rodar o mesmo nome de novo troca o terminal dele e deixa o outro em paz
    let again = e.core.create_terminal(named(&ws.id, "Lint")).await.unwrap();
    assert_ne!(again.id, lint.id);
    let ids: Vec<String> = e
        .core
        .list_terminals(&ws.id)
        .iter()
        .map(|t| t.id.clone())
        .collect();
    assert!(ids.contains(&install.id) && ids.contains(&again.id) && !ids.contains(&lint.id));
}

#[tokio::test]
async fn lista_de_scripts_com_nome_e_validada() {
    use aidle_store::NamedScript;

    let e = env();
    let ws = ready_workspace(&e, "valida").await;
    let try_with = |list: Vec<(&str, &str)>| {
        let patch = RepositoryPatch {
            named_scripts: Some(
                list.into_iter()
                    .map(|(n, c)| NamedScript {
                        name: n.into(),
                        command: c.into(),
                    })
                    .collect(),
            ),
            ..Default::default()
        };
        let core = e.core.clone();
        let rid = ws.repository_id.clone();
        async move { core.update_repository(&rid, patch).await }
    };
    for bad in [
        vec![("", "ls")],
        vec![("  ", "ls")],
        vec![("a", "   ")],
        vec![("a", "ls"), ("A", "ls")],
        vec![("a\nb", "ls")],
    ] {
        assert!(matches!(try_with(bad).await, Err(CoreError::Invalid(_))));
    }
    let too_long = "x".repeat(41);
    assert!(matches!(
        try_with(vec![(too_long.as_str(), "ls")]).await,
        Err(CoreError::Invalid(_))
    ));
    let saved = try_with(vec![("Build", "make")]).await.unwrap();
    assert_eq!(saved.named_scripts.len(), 1);
    // sem o campo, a lista fica como está
    let kept = e
        .core
        .update_repository(&ws.repository_id, RepositoryPatch::default())
        .await
        .unwrap();
    assert_eq!(kept.named_scripts[0].name, "Build");
}
