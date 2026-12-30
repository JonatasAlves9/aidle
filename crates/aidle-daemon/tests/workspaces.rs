// SPDX-License-Identifier: AGPL-3.0-or-later
mod common;

use aidle_daemon::{CoreError, NewWorkspaceRequest, ServerEvent};
use aidle_store::{RepositoryPatch, WorkspaceState};
use common::{env, git, wait_workspace};

fn req(repo_id: &str, name: &str) -> NewWorkspaceRequest {
    NewWorkspaceRequest {
        repository_id: repo_id.into(),
        name: Some(name.into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn registra_repositorio_e_recusa_duplicado_e_pasta_sem_git() {
    let e = env();
    let sub = e.repo_path.join("src");
    std::fs::create_dir(&sub).unwrap();
    // registra por uma subpasta: guarda a raiz
    let repo = e.core.register_repository(&sub).await.unwrap();
    assert_eq!(repo.name, "meu-repo");
    assert_eq!(repo.default_branch, "main");
    assert!(matches!(
        e.core.register_repository(&e.repo_path).await,
        Err(CoreError::Conflict(_))
    ));
    let fora = tempfile::tempdir().unwrap();
    assert!(matches!(
        e.core.register_repository(fora.path()).await,
        Err(CoreError::Invalid(_))
    ));
}

#[tokio::test]
async fn cria_workspace_com_copy_files_e_setup() {
    let e = env();
    std::fs::write(e.repo_path.join(".env"), "A=1").unwrap();
    let repo = e.core.register_repository(&e.repo_path).await.unwrap();
    let setup = if cfg!(windows) {
        // com os parâmetros por nome: por posição, o valor virou o nome do arquivo no CI
        "Set-Content -Path setup.txt -Value \"$env:WORKSPACE_NAME-$env:PORT\" -NoNewline"
    } else {
        "printf '%s-%s' \"$WORKSPACE_NAME\" \"$PORT\" > setup.txt"
    };
    let rid = repo.id.clone();
    e.core
        .db(move |s| {
            s.update_repository(
                &rid,
                RepositoryPatch {
                    setup_script: Some(Some(setup.into())),
                    copy_files: Some(vec![".env".into(), ".env.local".into()]),
                    ..Default::default()
                },
            )
        })
        .await
        .unwrap();

    let mut rx = e.core.bus.subscribe();
    let ws = e
        .core
        .create_workspace(req(&repo.id, "lisbon"))
        .await
        .unwrap();
    assert_eq!(
        (ws.state, ws.branch.as_str(), ws.setup_step),
        (WorkspaceState::Creating, "aidle/lisbon", 0)
    );
    assert_eq!(ws.port_base, Some(5100));

    let ws = wait_workspace(
        &mut rx,
        &ws.id,
        &[WorkspaceState::Ready, WorkspaceState::Failed],
    )
    .await;
    assert_eq!(ws.state, WorkspaceState::Ready, "{:?}", ws.failure_reason);
    assert_eq!(ws.setup_step, 3);
    let dir = std::path::Path::new(&ws.path);
    assert!(dir.join("README.md").exists());
    assert_eq!(std::fs::read_to_string(dir.join(".env")).unwrap(), "A=1");
    assert!(!dir.join(".env.local").exists());
    let log = e.core.setup_log(&ws.id).await.unwrap();
    assert!(
        dir.join("setup.txt").exists(),
        "o setup não criou o arquivo em {dir:?}; saída: {log:?}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("setup.txt"))
            .unwrap()
            .trim(),
        "lisbon-5100"
    );

    // a segunda ganha outra faixa de portas e um nome automático diferente
    let ws2 = e
        .core
        .create_workspace(NewWorkspaceRequest {
            repository_id: repo.id.clone(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(ws2.port_base, Some(5110));
    assert_ne!(ws2.name, "lisbon");
}

#[tokio::test]
async fn progresso_chega_passo_a_passo_pelo_bus() {
    let e = env();
    let repo = e.core.register_repository(&e.repo_path).await.unwrap();
    let mut rx = e.core.bus.subscribe();
    let ws = e
        .core
        .create_workspace(req(&repo.id, "oslo"))
        .await
        .unwrap();
    let mut steps = vec![];
    loop {
        let ServerEvent::WorkspaceUpdated(w) = &*rx.recv().await.unwrap() else {
            continue;
        };
        if w.id != ws.id {
            continue;
        }
        steps.push((w.state, w.setup_step));
        if w.state == WorkspaceState::Ready {
            break;
        }
    }
    use WorkspaceState::{Creating, Ready};
    assert_eq!(
        steps,
        [(Creating, 0), (Creating, 1), (Creating, 2), (Ready, 3)]
    );
}

#[tokio::test]
async fn setup_que_falha_pode_ser_retomado_do_mesmo_passo() {
    let e = env();
    let repo = e.core.register_repository(&e.repo_path).await.unwrap();
    // o script falha enquanto o arquivo `libera` não existir (fora do worktree, para a retomada)
    let flag = e._dir.path().join("libera");
    let script = if cfg!(windows) {
        format!(
            "if (-not (Test-Path '{}')) {{ Write-Output 'sem flag'; exit 7 }}",
            flag.display()
        )
    } else {
        format!(
            "[ -e '{}' ] || {{ echo sem flag; exit 7; }}",
            flag.display()
        )
    };
    let rid = repo.id.clone();
    e.core
        .db(move |s| {
            s.update_repository(
                &rid,
                RepositoryPatch {
                    setup_script: Some(Some(script)),
                    ..Default::default()
                },
            )
        })
        .await
        .unwrap();

    let mut rx = e.core.bus.subscribe();
    let ws = e
        .core
        .create_workspace(req(&repo.id, "tallinn"))
        .await
        .unwrap();
    let failed = wait_workspace(&mut rx, &ws.id, &[WorkspaceState::Failed]).await;
    assert_eq!(failed.failed_step.as_deref(), Some("Run setup script"));
    assert_eq!(failed.setup_step, 2, "worktree e copy já concluídos");
    let reason = failed.failure_reason.unwrap();
    assert!(
        reason.contains("code 7") && reason.contains("sem flag"),
        "{reason}"
    );

    // só retoma o que falhou
    assert!(matches!(
        e.core.retry_workspace_setup("nada").await,
        Err(CoreError::NotFound(_))
    ));

    std::fs::write(&flag, "").unwrap();
    e.core.retry_workspace_setup(&ws.id).await.unwrap();
    let ready = wait_workspace(&mut rx, &ws.id, &[WorkspaceState::Ready]).await;
    assert_eq!(ready.failure_reason, None);
    assert!(matches!(
        e.core.retry_workspace_setup(&ws.id).await,
        Err(CoreError::Conflict(_))
    ));
}

#[tokio::test]
async fn valida_nome_base_e_branch_antes_de_criar() {
    let e = env();
    let repo = e.core.register_repository(&e.repo_path).await.unwrap();
    let mut rx = e.core.bus.subscribe();
    let ws = e.core.create_workspace(req(&repo.id, "um")).await.unwrap();
    wait_workspace(&mut rx, &ws.id, &[WorkspaceState::Ready]).await;

    for bad in ["a/b", "..", "con", ".x", ""] {
        let r = e.core.create_workspace(NewWorkspaceRequest {
            repository_id: repo.id.clone(),
            name: Some(bad.into()),
            ..Default::default()
        });
        // nome vazio gera um automático; os demais são recusados
        if bad.is_empty() {
            r.await.unwrap();
        } else {
            assert!(matches!(r.await, Err(CoreError::Invalid(_))), "{bad:?}");
        }
    }
    assert!(matches!(
        e.core.create_workspace(req(&repo.id, "um")).await,
        Err(CoreError::Conflict(_))
    ));
    let mut r = req(&repo.id, "dois");
    r.base_branch = Some("nao-existe".into());
    assert!(matches!(
        e.core.create_workspace(r).await,
        Err(CoreError::Invalid(_))
    ));
    let mut r = req(&repo.id, "tres");
    r.branch = Some("aidle/um".into()); // já usada pelo workspace "um"
    assert!(matches!(
        e.core.create_workspace(r).await,
        Err(CoreError::Conflict(_))
    ));
    assert!(matches!(
        e.core.create_workspace(req("nada", "x")).await,
        Err(CoreError::NotFound(_))
    ));
}

#[tokio::test]
async fn arquivar_remove_o_worktree_mantem_a_branch_e_protege_alteracoes() {
    let e = env();
    let repo = e.core.register_repository(&e.repo_path).await.unwrap();
    let rid = repo.id.clone();
    let archive = "exit 1"; // `exit 1` vale em sh e em PowerShell
    e.core
        .db(move |s| {
            s.update_repository(
                &rid,
                RepositoryPatch {
                    archive_script: Some(Some(archive.into())),
                    ..Default::default()
                },
            )
        })
        .await
        .unwrap();
    let mut rx = e.core.bus.subscribe();
    let ws = e
        .core
        .create_workspace(req(&repo.id, "kyoto"))
        .await
        .unwrap();
    let ws = wait_workspace(&mut rx, &ws.id, &[WorkspaceState::Ready]).await;
    let dir = std::path::PathBuf::from(&ws.path);

    // criando ainda não pode arquivar; com alterações, só com force
    std::fs::write(dir.join("trabalho.txt"), "importante").unwrap();
    assert!(matches!(
        e.core.archive_workspace(&ws.id, false).await,
        Err(CoreError::Conflict(_))
    ));
    assert!(dir.exists());

    let out = e.core.archive_workspace(&ws.id, true).await.unwrap();
    assert_eq!(out.workspace.state, WorkspaceState::Archived);
    assert!(
        out.warning.unwrap().contains("archive script"),
        "script que falha não bloqueia"
    );
    assert!(!dir.exists());
    assert!(
        e.core
            .git
            .branch_exists(&e.repo_path, "aidle/kyoto")
            .await
            .unwrap()
    );
    // arquivar de novo é inofensivo, e o nome continua ocupado
    assert!(
        e.core
            .archive_workspace(&ws.id, false)
            .await
            .unwrap()
            .warning
            .is_none()
    );
    assert!(matches!(
        e.core.create_workspace(req(&repo.id, "kyoto")).await,
        Err(CoreError::Conflict(_))
    ));
}

#[tokio::test]
async fn arquivar_limpo_nao_precisa_de_force() {
    let e = env();
    let repo = e.core.register_repository(&e.repo_path).await.unwrap();
    let mut rx = e.core.bus.subscribe();
    let ws = e
        .core
        .create_workspace(req(&repo.id, "porto"))
        .await
        .unwrap();
    wait_workspace(&mut rx, &ws.id, &[WorkspaceState::Ready]).await;
    let out = e.core.archive_workspace(&ws.id, false).await.unwrap();
    assert_eq!(out.workspace.state, WorkspaceState::Archived);
    assert!(out.warning.is_none());
    // a porta da arquivada volta a ficar livre
    let ws2 = e
        .core
        .create_workspace(req(&repo.id, "lima"))
        .await
        .unwrap();
    assert_eq!(ws2.port_base, Some(5100));
}

#[tokio::test]
async fn reconciliacao_marca_criacoes_interrompidas_como_falhas() {
    let e = env();
    let repo = e.core.register_repository(&e.repo_path).await.unwrap();
    // simula um daemon que morreu no meio: registro `creating` sem tarefa rodando
    let rid = repo.id.clone();
    let ws = e
        .core
        .db(move |s| {
            let w = s.create_workspace(aidle_store::NewWorkspace {
                repository_id: rid,
                name: "riga".into(),
                branch: "aidle/riga".into(),
                base_branch: "main".into(),
                path: "/tmp/nao-importa".into(),
                port_base: None,
                title_pending: false,
            })?;
            s.mark_workspace_step(&w.id, 1)
        })
        .await
        .unwrap();
    assert_eq!(e.core.reconcile_workspaces().await.unwrap(), 1);
    let w = e.core.get_workspace(&ws.id).await.unwrap();
    assert_eq!(w.state, WorkspaceState::Failed);
    assert_eq!(w.failed_step.as_deref(), Some("Copy files"));
    assert_eq!(w.setup_step, 1);
}

#[tokio::test]
async fn retomada_aproveita_worktree_criado_antes_do_crash() {
    let e = env();
    let repo = e.core.register_repository(&e.repo_path).await.unwrap();
    // o daemon morreu depois do `git worktree add`, antes de registrar o passo
    let path = e.core.config.workspaces_root.join("meu-repo").join("seoul");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    git(
        &e.repo_path,
        &[
            "worktree",
            "add",
            "-b",
            "aidle/seoul",
            path.to_str().unwrap(),
            "main",
        ],
    );
    let (rid, p) = (repo.id.clone(), path.to_string_lossy().into_owned());
    let ws = e
        .core
        .db(move |s| {
            s.create_workspace(aidle_store::NewWorkspace {
                repository_id: rid,
                name: "seoul".into(),
                branch: "aidle/seoul".into(),
                base_branch: "main".into(),
                path: p,
                port_base: None,
                title_pending: false,
            })
        })
        .await
        .unwrap();
    e.core.reconcile_workspaces().await.unwrap();
    assert_eq!(
        e.core
            .get_workspace(&ws.id)
            .await
            .unwrap()
            .failed_step
            .as_deref(),
        Some("Create worktree")
    );

    let mut rx = e.core.bus.subscribe();
    e.core.retry_workspace_setup(&ws.id).await.unwrap();
    let ready = wait_workspace(
        &mut rx,
        &ws.id,
        &[WorkspaceState::Ready, WorkspaceState::Failed],
    )
    .await;
    assert_eq!(
        ready.state,
        WorkspaceState::Ready,
        "{:?}",
        ready.failure_reason
    );
}
