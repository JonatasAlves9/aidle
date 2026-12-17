// SPDX-License-Identifier: AGPL-3.0-or-later

//! WebSocket de um terminal (`/terminals/{id}/ws`). Ao conectar, o daemon manda a saída guardada
//! e segue ao vivo, em quadros binários; o fim do processo vem como texto. O navegador manda
//! [`TerminalInput`].

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use tokio::sync::broadcast::error::RecvError;

use super::AppState;
use super::dto::TerminalInput;
use super::error::ApiError;
use crate::terminals::{Terminal, TerminalEvent};

pub async fn handler(
    State(st): State<AppState>,
    Path(id): Path<String>,
    ws: WebSocketUpgrade,
) -> Response {
    match st.core.terminal(&id) {
        Err(e) => ApiError::from(e).into_response(),
        Ok(terminal) => ws.on_upgrade(move |socket| async move {
            if let Err(e) = serve(terminal, socket).await {
                tracing::debug!("websocket do terminal encerrado: {e}");
            }
        }),
    }
}

fn exit_message(code: Option<u32>) -> Message {
    Message::Text(
        serde_json::json!({"type": "exit", "code": code})
            .to_string()
            .into(),
    )
}

async fn serve(terminal: Arc<Terminal>, mut socket: WebSocket) -> anyhow::Result<()> {
    let (replay, exit, mut events) = terminal.attach();
    socket.send(Message::Binary(replay.into())).await?;
    if let Some(code) = exit {
        socket.send(exit_message(code)).await?;
    }
    loop {
        tokio::select! {
            event = events.recv() => match event {
                Ok(TerminalEvent::Output(data)) => {
                    socket.send(Message::Binary(data.to_vec().into())).await?;
                }
                Ok(TerminalEvent::Exit(code)) => socket.send(exit_message(code)).await?,
                // Ficou para trás: fecha, e o navegador reconecta com a saída guardada.
                Err(RecvError::Lagged(_) | RecvError::Closed) => break,
            },
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => match serde_json::from_str(text.as_str()) {
                    Ok(TerminalInput::Input { data }) => terminal.write(data.into_bytes()),
                    Ok(TerminalInput::Resize { cols, rows }) => terminal.resize(cols, rows),
                    Err(e) => tracing::debug!("mensagem de terminal ignorada: {e}"),
                },
                Some(Ok(Message::Close(_))) | None => break,
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(e.into()),
            },
        }
    }
    Ok(())
}
