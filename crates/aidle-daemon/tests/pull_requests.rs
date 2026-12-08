// SPDX-License-Identifier: AGPL-3.0-or-later

//! O fluxo de PR de ponta a ponta, com um `origin` local e o `gh` falso. Nada sai da máquina.

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use aidle_daemon::{CoreError, MergeMethod, NewPullRequestRequest, ServerEvent};
use aidle_store::{PullRequestLink, Workspace, WorkspaceStatus};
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

/// Um commit que chega ao `origin` por outra cópia: a do teste só o vê depois de um `fetch`.
fn commit_elsewhere(repo: &Path, file: &str) {
    let root = repo.parent().unwrap();
    git(root, &["clone", "origin.git", "outra"]);
    let other = root.join("outra");
    std::fs::write(other.join(file), "de fora\n").unwrap();
    git(&other, &["add", "."]);
    git(&other, &["commit", "-m", "de fora"]);
    git(&other, &["push", "origin", "main"]);
}

#[tokio::test]
async fn continue_segue_numa_branch_nova_da_base_atualizada() {
    let e = env();
    add_remote(&e.repo_path);
    let ws = with_open_pr(&e, "segue").await;
    let tree = PathBuf::from(&ws.path);

    let cedo = e.core.continue_workspace(&ws.id).await;
    assert!(
        matches!(cedo, Err(CoreError::Conflict(_))),
        "PR ainda aberto"
    );

    let status = e.core.pull_request_status(&ws.id).await.unwrap();
    let head = status.pr.unwrap().head_oid;
    e.core
        .merge_pull_request(&ws.id, MergeMethod::Squash, &head)
        .await
        .unwrap();
    commit_elsewhere(&e.repo_path, "depois.txt");

    std::fs::write(tree.join("solto.txt"), "x\n").unwrap();
    let sujo = e.core.continue_workspace(&ws.id).await;
    assert!(matches!(sujo, Err(CoreError::Conflict(_))), "há mudanças");
    std::fs::remove_file(tree.join("solto.txt")).unwrap();

    let out = e.core.continue_workspace(&ws.id).await.unwrap();
    assert_eq!(out.previous_branch, "aidle/segue");
    assert_eq!(out.warning, None);
    let now = out.workspace;
    assert_eq!(
        (now.branch.as_str(), now.base_branch.as_str()),
        ("aidle/segue-v1", "origin/main")
    );
    assert_eq!(now.status, WorkspaceStatus::InProgress);
    assert!(now.pull_request.is_none());
    assert!(tree.join("depois.txt").exists(), "a base foi buscada");
    assert!(tracked(&e.repo_path, "aidle/segue").contains("segue.txt"));

    let status = e.core.pull_request_status(&ws.id).await.unwrap();
    assert!(status.pr.is_none());
    assert_eq!((status.ahead, status.uncommitted), (0, false));
    assert!(e.core.workspace_changes(&ws.id).await.unwrap().is_empty());
}

#[tokio::test]
async fn continue_avisa_sobre_commits_que_ficaram_de_fora() {
    let e = env();
    add_remote(&e.repo_path);
    let ws = with_open_pr(&e, "sobra").await;
    let tree = PathBuf::from(&ws.path);
    let status = e.core.pull_request_status(&ws.id).await.unwrap();
    let head = status.pr.unwrap().head_oid;
    e.core
        .merge_pull_request(&ws.id, MergeMethod::Squash, &head)
        .await
        .unwrap();
    std::fs::write(tree.join("tarde.txt"), "x\n").unwrap();
    git(&tree, &["add", "."]);
    git(&tree, &["commit", "-m", "depois do merge"]);

    let out = e.core.continue_workspace(&ws.id).await.unwrap();
    assert!(out.warning.unwrap().contains("aidle/sobra"));
    assert!(tracked(&e.repo_path, "aidle/sobra").contains("tarde.txt"));
}

// --- conferência em segundo plano ---

/// Workspace com um PR aberto pelo Aidle.
async fn with_open_pr(e: &Env, name: &str) -> Workspace {
    let ws = ready_workspace(e, name).await;
    std::fs::write(PathBuf::from(&ws.path).join(format!("{name}.txt")), "oi\n").unwrap();
    e.core
        .create_pull_request(&ws.id, request(name))
        .await
        .unwrap();
    let ws = e.core.get_workspace(&ws.id).await.unwrap();
    assert_eq!(ws.pull_request.as_ref().unwrap().state, "open");
    ws
}

/// O PR muda no "GitHub", sem passar pelo Aidle (merge pelo site, por exemplo).
fn set_remote_state(e: &Env, number: u64, state: &str) {
    let file = e.repo_path.join(".git").join("fake-gh.json");
    let mut prs: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let pr = prs
        .iter_mut()
        .find(|p| p["number"].as_u64() == Some(number))
        .unwrap();
    pr["state"] = serde_json::json!(state);
    std::fs::write(&file, serde_json::json!(prs).to_string()).unwrap();
}

/// As chamadas `gh pr ...` feitas desde a última vez, esvaziando o registro.
fn take_gh_calls(e: &Env) -> Vec<String> {
    let file = e.repo_path.join(".git").join("fake-gh-calls.log");
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let _ = std::fs::remove_file(&file);
    text.lines().map(String::from).collect()
}

/// Liga ao workspace um PR que o "GitHub" não conhece: a consulta dele sempre falha.
async fn link_missing_pr(e: &Env, ws: &Workspace) {
    let id = ws.id.clone();
    let link = PullRequestLink {
        number: 99,
        url: "https://github.example/o/r/pull/99".into(),
        state: "open".into(),
    };
    e.core
        .db(move |s| s.link_pull_request(&id, &link))
        .await
        .unwrap();
}

#[tokio::test]
async fn conferencia_move_o_mergeado_para_done_e_consulta_so_os_abertos() {
    let e = env();
    add_remote(&e.repo_path);
    let a = with_open_pr(&e, "pr-a").await; // #1
    let b = with_open_pr(&e, "pr-b").await; // #2
    let sem_pr = ready_workspace(&e, "sem-pr").await;
    assert_eq!(a.status, WorkspaceStatus::Review);

    set_remote_state(&e, 1, "MERGED");
    take_gh_calls(&e);
    let report = e.core.check_open_pull_requests().await.unwrap();
    assert_eq!(
        (report.checked, report.changed, report.failed),
        (2, 1, 0),
        "{report:?}"
    );
    assert_eq!(report.problem, None);
    // só o estado, um PR por chamada; o workspace sem PR não custa nada
    assert_eq!(
        take_gh_calls(&e),
        ["pr view 1 --json state", "pr view 2 --json state"]
    );

    let a = e.core.get_workspace(&a.id).await.unwrap();
    assert_eq!(a.status, WorkspaceStatus::Done);
    assert_eq!(a.pull_request.unwrap().state, "merged");
    let b_now = e.core.get_workspace(&b.id).await.unwrap();
    assert_eq!(b_now.status, WorkspaceStatus::Review);
    let sem_pr = e.core.get_workspace(&sem_pr.id).await.unwrap();
    assert_eq!(sem_pr.status, WorkspaceStatus::InProgress);

    // o mergeado sai da conferência; o fechado só atualiza o link, sem mexer no status
    set_remote_state(&e, 2, "CLOSED");
    let report = e.core.check_open_pull_requests().await.unwrap();
    assert_eq!((report.checked, report.changed), (1, 1), "{report:?}");
    assert_eq!(take_gh_calls(&e), ["pr view 2 --json state"]);
    let b_now = e.core.get_workspace(&b.id).await.unwrap();
    assert_eq!(b_now.status, WorkspaceStatus::Review);
    assert_eq!(b_now.pull_request.unwrap().state, "closed");

    // sem nenhum PR aberto, nenhuma chamada (nem `gh auth status`, que não passa por aqui)
    let report = e.core.check_open_pull_requests().await.unwrap();
    assert_eq!(report, Default::default());
    assert!(take_gh_calls(&e).is_empty());
}

#[tokio::test]
async fn conferencia_segue_quando_um_pr_falha_e_ignora_arquivados() {
    let e = env();
    add_remote(&e.repo_path);
    let quebrado = ready_workspace(&e, "quebrado").await;
    link_missing_pr(&e, &quebrado).await;
    let bom = with_open_pr(&e, "bom").await; // #1
    let arquivado = with_open_pr(&e, "arquivado").await; // #2
    e.core
        .archive_workspace(&arquivado.id, false)
        .await
        .unwrap();

    set_remote_state(&e, 1, "MERGED");
    set_remote_state(&e, 2, "MERGED");
    take_gh_calls(&e);
    let report = e.core.check_open_pull_requests().await.unwrap();
    assert_eq!(
        (report.checked, report.changed, report.failed),
        (1, 1, 1),
        "{report:?}"
    );
    assert!(
        report.problem.as_deref().unwrap().starts_with("quebrado:"),
        "{report:?}"
    );
    assert_eq!(
        take_gh_calls(&e),
        ["pr view 99 --json state", "pr view 1 --json state"]
    );
    let bom = e.core.get_workspace(&bom.id).await.unwrap();
    assert_eq!(bom.status, WorkspaceStatus::Done);
    let arquivado = e.core.get_workspace(&arquivado.id).await.unwrap();
    assert_eq!(arquivado.pull_request.unwrap().state, "open");
}

#[tokio::test]
async fn conferencia_sem_gh_avisa_sem_falhar() {
    let e = env_with(|c| c.gh_program = Some(PathBuf::from("/caminho/que/nao/existe/gh")));
    let ws = ready_workspace(&e, "sem-gh").await;

    // sem PR aberto não há o que conferir, nem motivo para reclamar do `gh`
    let report = e.core.check_open_pull_requests().await.unwrap();
    assert_eq!(report, Default::default());

    link_missing_pr(&e, &ws).await;
    let report = e.core.check_open_pull_requests().await.unwrap();
    assert_eq!((report.checked, report.failed), (0, 0));
    assert!(report.problem.unwrap().contains("not installed"));
}

#[tokio::test]
async fn conferencia_periodica_avisa_pelo_bus() {
    let e = env_with(|c| c.pr_check_interval = Some(Duration::from_millis(50)));
    add_remote(&e.repo_path);
    let quebrado = ready_workspace(&e, "quebrado").await;
    link_missing_pr(&e, &quebrado).await;
    let ws = with_open_pr(&e, "periodico").await; // #1
    set_remote_state(&e, 1, "MERGED");

    let mut rx = e.core.bus.subscribe();
    let task = e.core.spawn_pull_request_checks().unwrap();
    let done = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            if let ServerEvent::WorkspaceUpdated(w) = &*rx.recv().await.unwrap()
                && w.id == ws.id
                && w.status == WorkspaceStatus::Done
            {
                return w.clone();
            }
        }
    })
    .await
    .expect("timeout esperando o merge chegar pelo bus");
    assert_eq!(done.pull_request.unwrap().state, "merged");

    // o PR quebrado continua falhando a cada rodada, e o laço continua de pé
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!task.is_finished());
    task.abort();
}

#[tokio::test]
async fn conferencia_desligada_nao_inicia() {
    let e = env();
    assert!(e.core.spawn_pull_request_checks().is_none());
}
