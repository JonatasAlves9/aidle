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
    let dir = tempfile::tempdir().unwrap();
    let repo_path = dir.path().join("meu-repo");
    std::fs::create_dir_all(&repo_path).unwrap();
    git(&repo_path, &["init", "-b", "main"]);
    std::fs::write(repo_path.join("README.md"), "oi\n").unwrap();
    git(&repo_path, &["add", "."]);
    git(&repo_path, &["commit", "-m", "inicial"]);

    let mut config = Config::new(dir.path().join("data"), dir.path().join("workspaces"));
    config.setup_timeout = Duration::from_secs(30);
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
