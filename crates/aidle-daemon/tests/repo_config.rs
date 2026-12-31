// SPDX-License-Identifier: AGPL-3.0-or-later
mod common;

use aidle_daemon::{CoreError, NewTerminalRequest, NewWorkspaceRequest, TerminalKind};
use aidle_store::WorkspaceState;
use common::{env, git, ready_workspace, wait_workspace};

const FILE: &str = r#"{ "scripts": { "setup": "echo ok > from-file.txt" }, "copy": [".env"] }"#;

#[tokio::test]
async fn aidle_json_so_roda_depois_de_aprovado_e_pede_de_novo_se_mudar() {
    let e = env();
    std::fs::write(e.repo_path.join("aidle.json"), FILE).unwrap();
    git(&e.repo_path, &["add", "aidle.json"]);
    git(&e.repo_path, &["commit", "-m", "config"]);
    std::fs::write(e.repo_path.join(".env"), "A=1").unwrap();
    let repo = e.core.register_repository(&e.repo_path).await.unwrap();

    let mut rx = e.core.bus.subscribe();
    let ws = e
        .core
        .create_workspace(NewWorkspaceRequest {
            repository_id: repo.id.clone(),
            name: Some("lisbon".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    let done = [WorkspaceState::Ready, WorkspaceState::Failed];
    let ws = wait_workspace(&mut rx, &ws.id, &done).await;
    assert_eq!(ws.state, WorkspaceState::Failed);
    let dir = std::path::Path::new(&ws.path);
    assert!(!dir.join("from-file.txt").exists());
    assert!(!dir.join(".env").exists());

    // o que foi visto não é mais o que está no disco: nada é aprovado
    let stale = e.core.trust_workspace_config(&ws.id, "{}".into()).await;
    assert!(matches!(stale, Err(CoreError::Conflict(_))));

    let config = e
        .core
        .trust_workspace_config(&ws.id, FILE.into())
        .await
        .unwrap();
    assert!(config.trusted);
    e.core.retry_workspace_setup(&ws.id).await.unwrap();
    let ws = wait_workspace(&mut rx, &ws.id, &done).await;
    assert_eq!(ws.state, WorkspaceState::Ready, "{:?}", ws.failure_reason);
    assert!(dir.join("from-file.txt").exists());
    assert!(dir.join(".env").exists());

    std::fs::write(
        dir.join("aidle.json"),
        r#"{ "scripts": { "run": "echo outro" } }"#,
    )
    .unwrap();
    let run = e
        .core
        .create_terminal(NewTerminalRequest {
            workspace_id: ws.id.clone(),
            kind: TerminalKind::Run,
            name: None,
            cols: 80,
            rows: 24,
        })
        .await;
    assert!(matches!(run, Err(CoreError::Conflict(_))));

    std::fs::write(dir.join("aidle.json"), "{ \"scritps\": {} }").unwrap();
    let config = e.core.workspace_config(&ws.id).await.unwrap();
    assert!(config.error.unwrap().contains("invalid aidle.json"));
}

#[tokio::test]
async fn aidle_json_define_scripts_com_nome_depois_de_aprovado() {
    let e = env();
    let ws = ready_workspace(&e, "arquivo").await;
    let dir = std::path::PathBuf::from(&ws.path);
    let file = r#"{ "namedScripts": [ { "name": "Reinstall", "command": "echo do-arquivo" } ] }"#;
    std::fs::write(dir.join("aidle.json"), file).unwrap();

    // sem aprovação, nada do arquivo vale
    let config = e.core.workspace_config(&ws.id).await.unwrap();
    assert!(!config.trusted && config.repository.named_scripts.is_empty());
    let r = e
        .core
        .create_terminal(NewTerminalRequest {
            workspace_id: ws.id.clone(),
            kind: TerminalKind::Script,
            name: Some("Reinstall".into()),
            cols: 80,
            rows: 24,
        })
        .await;
    assert!(matches!(r, Err(CoreError::Conflict(_))));

    let config = e
        .core
        .trust_workspace_config(&ws.id, file.into())
        .await
        .unwrap();
    assert_eq!(config.repository.named_scripts[0].name, "Reinstall");

    // um nome repetido ou sem comando invalida o arquivo, como qualquer outro erro
    std::fs::write(
        dir.join("aidle.json"),
        r#"{ "namedScripts": [ { "name": "A", "command": "x" }, { "name": "a", "command": "y" } ] }"#,
    )
    .unwrap();
    let config = e.core.workspace_config(&ws.id).await.unwrap();
    assert!(config.error.unwrap().contains("two scripts are named"));
}
