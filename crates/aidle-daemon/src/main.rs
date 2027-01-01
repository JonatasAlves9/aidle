// SPDX-License-Identifier: AGPL-3.0-or-later
use std::io::IsTerminal;
use std::net::SocketAddr;
use std::sync::Arc;

use aidle_agent::ClaudeAdapter;
use aidle_daemon::{Config, Core, Remote, load_or_create_token, router_with};
use aidle_store::Store;
use anyhow::{Context, Result};
use tracing_subscriber::EnvFilter;

/// Porta padrão do daemon. Pode ser sobrescrita com `AIDLE_PORT` (0 = porta livre qualquer).
const DEFAULT_PORT: u16 = 7433;

#[tokio::main]
async fn main() -> Result<()> {
    // O mesmo executável é o supervisor de cada agente (ADR 0008).
    if std::env::args().nth(1).as_deref() == Some(aidle_agent::HOST_ARG) {
        std::process::exit(aidle_agent::run_host(std::env::args_os().skip(2)));
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        // sem códigos de cor quando a saída vai para um arquivo
        .with_ansi(std::io::stdout().is_terminal())
        .init();

    let port = match std::env::var("AIDLE_PORT") {
        Ok(v) => v.parse::<u16>().context("AIDLE_PORT inválida")?,
        Err(_) => DEFAULT_PORT,
    };
    let config = Config::from_env()?;
    // Escuta antes de abrir o banco: uma segunda instância na mesma porta para aqui, sem
    // "reconciliar" as sessões da primeira.
    // Somente loopback: acesso remoto só entra depois, com TLS e autenticação (docs/architecture.md).
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("não foi possível escutar em {addr}"))?;

    let token = load_or_create_token(&config.data_dir)?;
    let store = Store::open(config.db_path()).context("não foi possível abrir o banco")?;

    let agent = match &config.claude_program {
        Some(p) => ClaudeAdapter::with_program(p),
        // procurado a cada uso: vale uma instalação feita com o daemon no ar
        None => ClaudeAdapter::auto(),
    };
    // sem o próprio caminho, os agentes funcionam, mas morrem com o daemon
    let agent = match std::env::current_exe() {
        Ok(exe) => agent.with_host(exe),
        Err(e) => {
            tracing::warn!("agentes não vão sobreviver a um reinício: {e}");
            agent
        }
    };
    let token_path = config.data_dir.join("token");
    let core = Core::new(config, store, Arc::new(agent));
    core.set_listen_addr(listener.local_addr()?);
    let workspaces = core.reconcile_workspaces().await?;
    let sessions = core.reconcile_sessions().await?;
    core.reconcile_routine_runs().await?;
    if workspaces + sessions > 0 {
        tracing::info!("reconciliados: {workspaces} workspace(s), {sessions} sessão(ões)");
    }

    // merges feitos no GitHub levam o workspace a `done` sem a UI aberta
    core.spawn_pull_request_checks();
    core.spawn_routine_scheduler();
    // celulares pareados: volta a escutar se estava ligado
    let remote = Remote::load(&core.config.data_dir);
    remote.start_saved(core.clone());

    println!(
        "aidle-daemon escutando em http://{}",
        listener.local_addr()?
    );
    println!("token da API em {}", token_path.display());

    // Um WebSocket aberto nunca termina sozinho, então não esperamos o fim das conexões:
    // no Ctrl+C, encerramos terminais e agentes ociosos e saímos. Quem está num turno continua.
    tokio::select! {
        r = axum::serve(listener, router_with(core.clone(), token, remote)) => r.context("erro no servidor")?,
        _ = stop_signal() => {
            tracing::info!("encerrando; agentes no meio de um turno continuam");
            core.shutdown_terminals();
            core.shutdown_sessions().await;
        }
    }
    Ok(())
}

/// Ctrl+C ou, em Unix, o `SIGTERM` de um `kill`.
async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
