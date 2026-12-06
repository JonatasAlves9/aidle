use std::net::SocketAddr;

use anyhow::{Context, Result};

/// Porta padrão do daemon. Pode ser sobrescrita com `AIDLE_PORT` (0 = porta livre qualquer).
const DEFAULT_PORT: u16 = 7433;

#[tokio::main]
async fn main() -> Result<()> {
    let port = match std::env::var("AIDLE_PORT") {
        Ok(v) => v.parse::<u16>().context("AIDLE_PORT inválida")?,
        Err(_) => DEFAULT_PORT,
    };
    // Somente loopback: acesso remoto só entra depois, com TLS e autenticação (docs/architecture.md).
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("não foi possível escutar em {addr}"))?;
    println!(
        "aidle-daemon escutando em http://{}",
        listener.local_addr()?
    );

    axum::serve(listener, aidle_daemon::router())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .context("erro no servidor")?;
    Ok(())
}
