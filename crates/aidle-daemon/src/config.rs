// SPDX-License-Identifier: AGPL-3.0-or-later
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
    /// De quanto em quanto tempo conferir, em segundo plano, os PRs abertos dos workspaces.
    /// `None` desliga a conferência.
    pub pr_check_interval: Option<Duration>,
    /// Pausa entre um PR e o próximo na mesma conferência, para não chamar o `gh` em rajada.
    pub pr_check_spacing: Duration,
    /// Quanto juntar avisos de tarefas antes de acordar o conductor.
    pub task_update_delay: Duration,
    /// Janela do limite de despertares do conductor.
    pub task_update_window: Duration,
    /// De onde vêm as curiosidades do mascote; `{lang}`, `{month}` e `{day}` são trocados.
    /// `None` desliga o recurso (nenhuma chamada de rede).
    pub curiosities_url: Option<String>,
    /// Quanto o envio do conductor a uma sessão automática espera a sua resposta.
    pub approval_timeout: Duration,
}

/// Padrão de `pr_check_interval`: merges não são urgentes, e cada PR custa uma chamada ao `gh`.
pub const DEFAULT_PR_CHECK_INTERVAL: Duration = Duration::from_secs(5 * 60);

/// O "Neste dia" da Wikipedia: gratuito, sem chave, no idioma da interface.
pub const DEFAULT_CURIOSITIES_URL: &str =
    "https://{lang}.wikipedia.org/api/rest_v1/feed/onthisday/all/{month}/{day}";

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
            pr_check_interval: Some(DEFAULT_PR_CHECK_INTERVAL),
            pr_check_spacing: Duration::from_secs(2),
            task_update_delay: Duration::from_secs(3),
            task_update_window: Duration::from_secs(60),
            curiosities_url: Some(DEFAULT_CURIOSITIES_URL.into()),
            approval_timeout: Duration::from_secs(10 * 60),
        }
    }

    /// `AIDLE_DATA_DIR`, `AIDLE_WORKSPACES_DIR`, `AIDLE_CLAUDE`, `AIDLE_GH` e
    /// `AIDLE_PR_CHECK_SECS` (`0` desliga) sobrescrevem os padrões.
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
        if let Ok(v) = std::env::var("AIDLE_PR_CHECK_SECS") {
            cfg.pr_check_interval = parse_interval(&v)?;
        }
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

/// Segundos; `0` desliga. Abaixo de um minuto vira um minuto, para não gastar a cota do GitHub.
fn parse_interval(v: &str) -> anyhow::Result<Option<Duration>> {
    let secs: u64 = v.trim().parse().map_err(|_| {
        anyhow::anyhow!("AIDLE_PR_CHECK_SECS inválida: {v:?} (use segundos, 0 desliga)")
    })?;
    Ok((secs > 0).then(|| Duration::from_secs(secs.max(60))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_pr_check_interval() {
        assert_eq!(parse_interval("0").unwrap(), None);
        assert_eq!(
            parse_interval(" 600 ").unwrap(),
            Some(Duration::from_secs(600))
        );
        assert_eq!(parse_interval("5").unwrap(), Some(Duration::from_secs(60)));
        assert!(parse_interval("5m").is_err());
    }
}
