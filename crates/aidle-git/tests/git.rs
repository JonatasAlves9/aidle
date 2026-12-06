use std::path::{Path, PathBuf};
use std::time::Duration;

use aidle_git::*;

/// Roda `git` síncrono no preparo dos testes, com identidade fixa (CI não tem `user.name`).
fn sh_git(cwd: &Path, args: &[&str]) {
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

/// Repositório temporário com um commit na branch `main`.
fn init_repo() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("meu-repo");
    std::fs::create_dir_all(&repo).unwrap();
    sh_git(&repo, &["init", "-b", "main"]);
    std::fs::write(repo.join("README.md"), "oi\n").unwrap();
    sh_git(&repo, &["add", "."]);
    sh_git(&repo, &["commit", "-m", "inicial"]);
    (dir, repo)
}

fn same_path(a: &Path, b: &Path) -> bool {
    std::fs::canonicalize(a).unwrap() == std::fs::canonicalize(b).unwrap()
}

#[tokio::test]
async fn detecta_repositorio() {
    let (_d, repo) = init_repo();
    sh_git(
        &repo,
        &["remote", "add", "origin", "https://example.com/a/b.git"],
    );
    let sub = repo.join("src");
    std::fs::create_dir(&sub).unwrap();

    // Funciona a partir de uma subpasta e acha a raiz.
    let info = Git::new().detect_repo(&sub).await.unwrap();
    assert!(same_path(&info.root, &repo));
    assert_eq!(info.name, "meu-repo");
    assert_eq!(
        info.remote_url.as_deref(),
        Some("https://example.com/a/b.git")
    );
    assert_eq!(info.default_branch, "main");
}

#[tokio::test]
async fn pasta_fora_de_repositorio_e_recusada() {
    let dir = tempfile::tempdir().unwrap();
    let err = Git::new().detect_repo(dir.path()).await.unwrap_err();
    assert!(matches!(err, GitError::NotARepository(_)), "{err}");
}

#[tokio::test]
async fn cria_e_remove_worktree_mantendo_a_branch() {
    let (d, repo) = init_repo();
    let git = Git::new();
    let wt = d.path().join("workspaces").join("meu-repo").join("lisbon");

    git.create_worktree(CreateWorktree {
        repo: &repo,
        path: &wt,
        branch: "aidle/lisbon",
        base: "main",
    })
    .await
    .unwrap();
    assert!(wt.join("README.md").exists());
    assert!(git.branch_exists(&repo, "aidle/lisbon").await.unwrap());
    assert!(
        git.list_branches(&repo)
            .await
            .unwrap()
            .contains(&"aidle/lisbon".to_string())
    );

    git.remove_worktree(&repo, &wt, false).await.unwrap();
    assert!(!wt.exists());
    assert!(
        git.branch_exists(&repo, "aidle/lisbon").await.unwrap(),
        "a branch deve ficar"
    );

    // Remover de novo é inofensivo, e a branch pode ser apagada à parte.
    git.remove_worktree(&repo, &wt, false).await.unwrap();
    git.delete_branch(&repo, "aidle/lisbon", false)
        .await
        .unwrap();
    assert!(!git.branch_exists(&repo, "aidle/lisbon").await.unwrap());
}

#[tokio::test]
async fn ref_exists_e_is_dirty() {
    let (d, repo) = init_repo();
    let git = Git::new();
    assert!(git.ref_exists(&repo, "main").await.unwrap());
    assert!(git.ref_exists(&repo, "HEAD").await.unwrap());
    for bad in ["nao-existe", "", "--help"] {
        assert!(!git.ref_exists(&repo, bad).await.unwrap(), "{bad:?}");
    }
    let wt = d.path().join("wt");
    git.create_worktree(CreateWorktree {
        repo: &repo,
        path: &wt,
        branch: "b",
        base: "main",
    })
    .await
    .unwrap();
    assert!(!git.is_dirty(&wt).await.unwrap());
    std::fs::write(wt.join("novo.txt"), "x").unwrap();
    assert!(git.is_dirty(&wt).await.unwrap());
}

#[tokio::test]
async fn remover_worktree_sujo_exige_force() {
    let (d, repo) = init_repo();
    let git = Git::new();
    let wt = d.path().join("wt");
    git.create_worktree(CreateWorktree {
        repo: &repo,
        path: &wt,
        branch: "b",
        base: "main",
    })
    .await
    .unwrap();
    std::fs::write(wt.join("novo.txt"), "sujeira").unwrap();
    sh_git(&wt, &["add", "novo.txt"]);

    assert!(matches!(
        git.remove_worktree(&repo, &wt, false).await,
        Err(GitError::Command { .. })
    ));
    assert!(wt.exists());
    git.remove_worktree(&repo, &wt, true).await.unwrap();
    assert!(!wt.exists());
}

#[tokio::test]
async fn recusa_branch_repetida_caminho_existente_e_nomes_ruins() {
    let (d, repo) = init_repo();
    let git = Git::new();
    let wt = d.path().join("wt");
    git.create_worktree(CreateWorktree {
        repo: &repo,
        path: &wt,
        branch: "x",
        base: "main",
    })
    .await
    .unwrap();
    // mesma branch em outro diretório
    let wt2 = d.path().join("wt2");
    assert!(matches!(
        git.create_worktree(CreateWorktree {
            repo: &repo,
            path: &wt2,
            branch: "x",
            base: "main"
        })
        .await,
        Err(GitError::Command { .. })
    ));
    // diretório já existente
    assert!(matches!(
        git.create_worktree(CreateWorktree {
            repo: &repo,
            path: &wt,
            branch: "y",
            base: "main"
        })
        .await,
        Err(GitError::InvalidPath(_))
    ));
    // nomes de branch inválidos
    for bad in ["-rf", "a..b", "a b", "", "x.lock"] {
        let wt3 = d.path().join("wt3");
        assert!(
            matches!(
                git.create_worktree(CreateWorktree {
                    repo: &repo,
                    path: &wt3,
                    branch: bad,
                    base: "main"
                })
                .await,
                Err(GitError::InvalidName(_))
            ),
            "{bad:?}"
        );
        assert!(!wt3.exists());
    }
    // base inexistente
    let wt4 = d.path().join("wt4");
    assert!(
        git.create_worktree(CreateWorktree {
            repo: &repo,
            path: &wt4,
            branch: "z",
            base: "nao-existe"
        })
        .await
        .is_err()
    );
}

#[tokio::test]
async fn criacoes_paralelas_no_mesmo_repositorio() {
    let (d, repo) = init_repo();
    let git = Git::new();
    let mut tasks = vec![];
    for i in 0..8 {
        let (git, repo, path) = (git.clone(), repo.clone(), d.path().join(format!("wt{i}")));
        tasks.push(tokio::spawn(async move {
            git.create_worktree(CreateWorktree {
                repo: &repo,
                path: &path,
                branch: &format!("par/{i}"),
                base: "main",
            })
            .await
        }));
    }
    for t in tasks {
        t.await.unwrap().unwrap();
    }
    assert_eq!(git.list_branches(&repo).await.unwrap().len(), 9);
}

#[test]
fn valida_nomes_de_workspace() {
    for ok in ["lisbon", "feat-1", "a_b.c", "X"] {
        validate_workspace_name(ok).unwrap();
    }
    let long = "a".repeat(65);
    for bad in [
        "", ".oculto", "a/b", "a\\b", "a b", "..", "a..b", "fim.", "con", "NUL", "ç", &long,
    ] {
        assert!(validate_workspace_name(bad).is_err(), "{bad:?}");
    }
}

#[tokio::test]
async fn copia_arquivos_pastas_e_ignora_ausentes() {
    let dir = tempfile::tempdir().unwrap();
    let (from, to) = (dir.path().join("a"), dir.path().join("b"));
    std::fs::create_dir_all(from.join("config/sub")).unwrap();
    std::fs::create_dir_all(&to).unwrap();
    std::fs::write(from.join(".env"), "A=1").unwrap();
    std::fs::write(from.join("config/x.json"), "{}").unwrap();
    std::fs::write(from.join("config/sub/y.json"), "[]").unwrap();

    let entries = [".env".into(), "config".into(), ".env.local".into()];
    let r = copy_files(&from, &to, &entries).await.unwrap();
    assert_eq!(r.copied, [".env", "config"]);
    assert_eq!(r.missing, [".env.local"]);
    assert_eq!(std::fs::read_to_string(to.join(".env")).unwrap(), "A=1");
    assert_eq!(
        std::fs::read_to_string(to.join("config/sub/y.json")).unwrap(),
        "[]"
    );
}

#[tokio::test]
async fn copia_recusa_caminhos_fora_do_repositorio() {
    let dir = tempfile::tempdir().unwrap();
    let (from, to) = (dir.path().join("a"), dir.path().join("b"));
    std::fs::create_dir_all(&from).unwrap();
    std::fs::create_dir_all(&to).unwrap();
    std::fs::write(dir.path().join("segredo"), "x").unwrap();
    for bad in [
        "../segredo",
        "/etc/passwd",
        "a/../../segredo",
        ".git",
        ".git/config",
        "",
    ] {
        let err = copy_files(&from, &to, &[bad.to_string()])
            .await
            .unwrap_err();
        assert!(matches!(err, GitError::InvalidPath(_)), "{bad:?}");
    }
    assert!(!to.join("segredo").exists());
}

#[cfg(unix)]
#[tokio::test]
async fn copia_ignora_links_simbolicos() {
    let dir = tempfile::tempdir().unwrap();
    let (from, to) = (dir.path().join("a"), dir.path().join("b"));
    std::fs::create_dir_all(&from).unwrap();
    std::fs::create_dir_all(&to).unwrap();
    std::fs::write(dir.path().join("fora"), "segredo").unwrap();
    std::os::unix::fs::symlink(dir.path().join("fora"), from.join(".env")).unwrap();
    let r = copy_files(&from, &to, &[".env".into()]).await.unwrap();
    assert_eq!(r.missing, [".env"]);
    assert!(!to.join(".env").exists());
}

fn spec(script: &str, cwd: &Path) -> ScriptSpec {
    ScriptSpec {
        script: script.into(),
        cwd: cwd.to_path_buf(),
        env: vec![],
        shell: None,
        timeout: Some(Duration::from_secs(30)),
    }
}

#[tokio::test]
async fn script_com_sucesso_captura_saida() {
    let dir = tempfile::tempdir().unwrap();
    let r = run_script(&spec("echo ola-aidle", dir.path()))
        .await
        .unwrap();
    assert!(r.success);
    assert_eq!(r.exit_code, Some(0));
    assert!(r.output_tail.contains("ola-aidle"), "{:?}", r.output_tail);
}

#[tokio::test]
async fn script_com_falha_devolve_codigo_e_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let script = if cfg!(windows) {
        "[Console]::Error.WriteLine('deu-ruim'); exit 3"
    } else {
        "echo deu-ruim >&2; exit 3"
    };
    let r = run_script(&spec(script, dir.path())).await.unwrap();
    assert!(!r.success);
    assert_eq!(r.exit_code, Some(3));
    assert!(r.output_tail.contains("deu-ruim"), "{:?}", r.output_tail);
}

#[tokio::test]
async fn script_recebe_variaveis_e_roda_no_diretorio_certo() {
    let dir = tempfile::tempdir().unwrap();
    let env = ScriptEnv {
        workspace_name: "lisbon".into(),
        workspace_path: dir.path().to_path_buf(),
        root_path: PathBuf::from("/raiz"),
        base_branch: "main".into(),
        port: Some(5101),
    };
    let mut s = spec(
        if cfg!(windows) {
            "echo \"$env:WORKSPACE_NAME $env:PORT $env:BASE_BRANCH\"; (Get-Location).Path"
        } else {
            "echo \"$WORKSPACE_NAME $PORT $BASE_BRANCH\"; pwd"
        },
        dir.path(),
    );
    s.env = env.vars();
    let r = run_script(&s).await.unwrap();
    assert!(
        r.output_tail.contains("lisbon 5101 main"),
        "{:?}",
        r.output_tail
    );
    let last = r.output_tail.lines().last().unwrap().trim();
    assert!(same_path(Path::new(last), dir.path()), "{last:?}");
}

#[tokio::test]
async fn script_estoura_o_tempo_e_e_morto() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = spec(
        if cfg!(windows) {
            "Start-Sleep 30"
        } else {
            "exec sleep 30"
        },
        dir.path(),
    );
    s.timeout = Some(Duration::from_millis(300));
    let t = std::time::Instant::now();
    let r = run_script(&s).await.unwrap();
    assert!(r.timed_out && !r.success && r.exit_code.is_none());
    assert!(t.elapsed() < Duration::from_secs(10));
}

#[tokio::test]
async fn saida_longa_fica_limitada_ao_fim() {
    let dir = tempfile::tempdir().unwrap();
    let script = if cfg!(windows) {
        "1..20000 | ForEach-Object { \"linha $_\" }"
    } else {
        "i=1; while [ $i -le 20000 ]; do echo linha $i; i=$((i+1)); done"
    };
    let r = run_script(&spec(script, dir.path())).await.unwrap();
    assert!(r.success);
    assert!(r.output_tail.len() <= 16 * 1024);
    assert!(r.output_tail.contains("linha 20000"));
    assert!(!r.output_tail.contains("linha 1\n"));
}
