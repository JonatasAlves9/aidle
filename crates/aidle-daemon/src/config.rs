use std::path::PathBuf;
use std::time::Duration;

/// Configuração do daemon. Os padrões vêm do ambiente (`Config::from_env`).
#[derive(Debug, Clone)]
pub struct Config {
    /// Banco, token e demais dados do daemon (`~/.aidle`).
    pub data_dir: PathBuf,
    /// Onde ficam os worktrees: `<workspaces_root>/<repositório>/<workspace>` (`~/aidle/workspaces`).
    pub workspaces_root: PathBuf,
    /// Prefixo das branches criadas para os workspaces.
    pub branch_prefix: String,
    /// Limite do script de setup.
    pub setup_timeout: Duration,
    /// Executável do agente. `None` procura `claude` no PATH.
    pub claude_program: Option<PathBuf>,
    /// Executável do GitHub CLI. `None` procura `gh` no PATH.
    pub gh_program: Option<PathBuf>,
    /// Origens de navegador aceitas além de `localhost` (ex.: `tauri://localhost`).
    pub allowed_origins: Vec<String>,
}

impl Config {
    pub fn new(data_dir: PathBuf, workspaces_root: PathBuf) -> Self {
        Self {
            data_dir,
            workspaces_root,
            branch_prefix: "aidle/".into(),
            setup_timeout: Duration::from_secs(10 * 60),
            claude_program: None,
            gh_program: None,
            allowed_origins: vec![],
        }
    }

    /// `AIDLE_DATA_DIR`, `AIDLE_WORKSPACES_DIR`, `AIDLE_CLAUDE` e `AIDLE_GH` sobrescrevem os padrões.
    pub fn from_env() -> anyhow::Result<Self> {
        let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
        let home = || {
            std::env::home_dir().ok_or_else(|| {
                anyhow::anyhow!(
                    "não achei a pasta do usuário; defina AIDLE_DATA_DIR e AIDLE_WORKSPACES_DIR"
                )
            })
        };
        let data_dir = match var("AIDLE_DATA_DIR") {
            Some(d) => d,
            None => home()?.join(".aidle"),
        };
        let workspaces_root = match var("AIDLE_WORKSPACES_DIR") {
            Some(d) => d,
            None => home()?.join("aidle").join("workspaces"),
        };
        let mut cfg = Self::new(data_dir, workspaces_root);
        cfg.claude_program = var("AIDLE_CLAUDE");
        cfg.gh_program = var("AIDLE_GH");
        if let Ok(v) = std::env::var("AIDLE_ALLOWED_ORIGINS") {
            cfg.allowed_origins = v
                .split(',')
                .map(|o| o.trim().to_string())
                .filter(|o| !o.is_empty())
                .collect();
        }
        Ok(cfg)
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("aidle.db")
    }
}
