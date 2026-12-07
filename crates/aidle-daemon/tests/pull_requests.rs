//! O fluxo de PR de ponta a ponta, com um `origin` local e o `gh` falso. Nada sai da máquina.

mod common;

use std::path::{Path, PathBuf};

use aidle_daemon::{CoreError, MergeMethod, NewPullRequestRequest};
use aidle_store::WorkspaceStatus;
use common::*;

fn request(title: &str) -> NewPullRequestRequest {
    NewPullRequestRequest {
        title: title.into(),
        body: "Descrição.".into(),
        draft: false,
    }
}

/// Cria o `origin` (um repositório bare) e dá identidade ao git do teste.
fn add_remote(repo: &Path) {
    let bare = repo.parent().unwrap().join("origin.git");
    git(
        repo,
        &["init", "--bare", "-b", "main", bare.to_str().unwrap()],
    );
    git(repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
    git(repo, &["push", "origin", "main"]);
    for (key, value) in [
        ("user.name", "Teste"),
        ("user.email", "teste@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git(repo, &["config", key, value]);
    }
}

fn tracked(repo: &Path, reference: &str) -> String {
    let out = std::process::Command::new("git")
        .args(["ls-tree", "-r", "--name-only", reference])
        .current_dir(repo)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[tokio::test]
async fn cria_atualiza_e_faz_merge_movendo_o_status() {
    let e = env();
    add_remote(&e.repo_path);
    let ws = ready_workspace(&e, "pr").await;
    let tree = PathBuf::from(&ws.path);

    let status = e.core.pull_request_status(&ws.id).await.unwrap();
    assert_eq!(status.unavailable, None);
    assert!(status.pr.is_none());
    assert_eq!((status.ahead, status.uncommitted), (0, false));

    let nothing = e.core.create_pull_request(&ws.id, request("vazio")).await;
    assert!(
        matches!(nothing, Err(CoreError::Conflict(_))),
        "{nothing:?}"
    );

    std::fs::write(tree.join("novo.txt"), "oi\n").unwrap();
    std::fs::create_dir_all(tree.join(".context")).unwrap();
    std::fs::write(tree.join(".context/nota.md"), "privado\n").unwrap();
    let status = e
        .core
        .create_pull_request(&ws.id, request("-x adiciona novo"))
        .await
        .unwrap();
    let pr = status.pr.unwrap();
    assert_eq!((pr.number, pr.state), (1, "open"));
    assert_eq!(pr.title, "-x adiciona novo");
    assert_eq!(pr.body, "Descrição.");
    assert_eq!((status.uncommitted, status.unpushed), (false, 0));
    let sent = tracked(&e.repo_path, "origin/aidle/pr");
    assert!(
        sent.contains("novo.txt") && !sent.contains(".context"),
        "{sent}"
    );

    let now = e.core.get_workspace(&ws.id).await.unwrap();
    assert_eq!(now.status, WorkspaceStatus::Review);
    assert_eq!(now.pull_request.unwrap().state, "open");

    // o usuário manda no status enquanto o estado do PR não muda
    e.core
        .set_workspace_status(&ws.id, WorkspaceStatus::InProgress)
        .await
        .unwrap();
    e.core.pull_request_status(&ws.id).await.unwrap();
    let now = e.core.get_workspace(&ws.id).await.unwrap();
    assert_eq!(now.status, WorkspaceStatus::InProgress);

    std::fs::write(tree.join("novo.txt"), "oi de novo\n").unwrap();
    let status = e.core.pull_request_status(&ws.id).await.unwrap();
    assert!(status.uncommitted);
    let status = e.core.push_pull_request(&ws.id, "ajuste").await.unwrap();
    let pr = status.pr.unwrap();
    assert_eq!(pr.commits[0].title, "ajuste");

    let stale = e
        .core
        .merge_pull_request(&ws.id, MergeMethod::Squash, "0000000")
        .await;
    assert!(matches!(stale, Err(CoreError::Host(_))), "{stale:?}");
    let status = e
        .core
        .merge_pull_request(&ws.id, MergeMethod::Squash, &pr.head_oid)
        .await
        .unwrap();
    assert_eq!(status.pr.unwrap().state, "merged");
    let now = e.core.get_workspace(&ws.id).await.unwrap();
    assert_eq!(now.status, WorkspaceStatus::Done);
}

#[tokio::test]
async fn sem_remoto_explica_o_motivo() {
    let e = env();
    let ws = ready_workspace(&e, "local").await;
    let status = e.core.pull_request_status(&ws.id).await.unwrap();
    assert!(status.unavailable.unwrap().contains("origin"));
    let r = e.core.create_pull_request(&ws.id, request("x")).await;
    assert!(matches!(r, Err(CoreError::Conflict(_))), "{r:?}");
}
