// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(dead_code)] // cada teste de integração usa uma parte

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use aidle_agent::ClaudeAdapter;
use aidle_daemon::{Config, Core, ServerEvent};
use aidle_store::{Store, Workspace, WorkspaceState};
use tokio::sync::broadcast::Receiver;

pub struct Env {
    pub _dir: tempfile::TempDir,
    pub core: Core,
    pub repo_path: PathBuf,
}

pub fn git(cwd: &Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=Teste",
            "-c",
            "user.email=teste@example.com",
        ])
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Daemon de teste: banco em memória, repositório git temporário e agente falso.
pub fn env() -> Env {
    env_with(|_| {})
}

/// Como [`env`], ajustando a configuração antes de criar o núcleo.
pub fn env_with(adjust: impl FnOnce(&mut Config)) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let repo_path = dir.path().join("meu-repo");
    std::fs::create_dir_all(&repo_path).unwrap();
    git(&repo_path, &["init", "-b", "main"]);
    std::fs::write(repo_path.join("README.md"), "oi\n").unwrap();
    git(&repo_path, &["add", "."]);
    git(&repo_path, &["commit", "-m", "inicial"]);

    let mut config = Config::new(dir.path().join("data"), dir.path().join("workspaces"));
    config.setup_timeout = Duration::from_secs(30);
    // nunca o `gh` de verdade
    config.gh_program = Some(aidle_host::testing::fake_gh_path());
    // a conferência de PRs só roda quando o teste pede, e sem pausas
    config.pr_check_interval = None;
    config.pr_check_spacing = Duration::ZERO;
    // os testes nunca chamam a rede
    config.curiosities_url = None;
    adjust(&mut config);
    let agent = Arc::new(ClaudeAdapter::with_program(
        aidle_agent::testing::fake_claude_path(),
    ));
    let core = Core::new(config, Store::open_in_memory().unwrap(), agent);
    Env {
        _dir: dir,
        core,
        repo_path,
    }
}

/// Espera, pelo bus, um workspace chegar a um dos estados.
pub async fn wait_workspace(
    rx: &mut Receiver<Arc<ServerEvent>>,
    id: &str,
    states: &[WorkspaceState],
) -> Workspace {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            if let ServerEvent::WorkspaceUpdated(w) = &*rx.recv().await.unwrap()
                && w.id == id
                && states.contains(&w.state)
            {
                return w.clone();
            }
        }
    })
    .await
    .expect("timeout esperando o workspace")
}

use aidle_daemon::{NewSessionRequest, NewWorkspaceRequest};
use aidle_store::{EventType, Session, SessionState};

/// Cria um workspace e espera ficar pronto.
pub async fn ready_workspace(e: &Env, name: &str) -> Workspace {
    let repo = match e.core.list_repositories().await.unwrap().into_iter().next() {
        Some(r) => r,
        None => e.core.register_repository(&e.repo_path).await.unwrap(),
    };
    let mut rx = e.core.bus.subscribe();
    let ws = e
        .core
        .create_workspace(NewWorkspaceRequest {
            repository_id: repo.id,
            name: Some(name.into()),
            ..Default::default()
        })
        .await
        .unwrap();
    wait_workspace(&mut rx, &ws.id, &[WorkspaceState::Ready]).await
}

pub async fn new_session(e: &Env, ws: &Workspace) -> Session {
    e.core
        .create_session(NewSessionRequest {
            workspace_id: ws.id.clone(),
            ..Default::default()
        })
        .await
        .unwrap()
}

/// Consome o bus até a sessão chegar ao estado; devolve tudo que passou (inclusive o estado).
pub async fn until_state(
    rx: &mut Receiver<Arc<ServerEvent>>,
    session_id: &str,
    state: SessionState,
) -> Vec<Arc<ServerEvent>> {
    let mut seen = vec![];
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let ev = rx.recv().await.unwrap();
            let hit = matches!(&*ev, ServerEvent::SessionUpdated(s) if s.id == session_id && s.state == state);
            seen.push(ev);
            if hit {
                return;
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timeout esperando a sessão ficar {state}; vi {seen:#?}"));
    seen
}

/// Tipos dos eventos persistidos que passaram, na ordem.
pub fn event_types(seen: &[Arc<ServerEvent>], session_id: &str) -> Vec<EventType> {
    seen.iter()
        .filter_map(|e| match &**e {
            ServerEvent::SessionEvent(ev) if ev.session_id == session_id => Some(ev.event_type),
            _ => None,
        })
        .collect()
}

pub fn find_event(
    seen: &[Arc<ServerEvent>],
    session_id: &str,
    ty: EventType,
) -> Option<aidle_store::SessionEvent> {
    seen.iter().find_map(|e| match &**e {
        ServerEvent::SessionEvent(ev) if ev.session_id == session_id && ev.event_type == ty => {
            Some(ev.clone())
        }
        _ => None,
    })
}
