// SPDX-License-Identifier: AGPL-3.0-or-later

//! WebSocket de eventos (`/ws?token=…&lastEventId=…`). Só o daemon fala; comandos vão por REST.
//!
//! Protocolo:
//! - a primeira mensagem é sempre `hello`, com o maior id de evento gravado;
//! - com `lastEventId`, os eventos de sessão gravados depois dele são reenviados em seguida;
//! - `workspace.updated` e `session.updated` trazem o estado inteiro e não são reenviados: ao
//!   reconectar, o cliente busca `/snapshot`;
//! - `resync` diz que o cliente perdeu mensagens e precisa refazer o snapshot.

use std::time::Duration;

use axum::extract::rejection::QueryRejection;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use tokio::sync::broadcast::error::RecvError;

use super::AppState;
use super::dto::ServerMessage;
use super::error::ApiError;
use super::routes::session_view;
use crate::bus::ServerEvent;
use crate::core::Core;

const REPLAY_PAGE: u32 = 500;
/// Atraso maior que isto não é reenviado: o cliente recebe `resync`.
const REPLAY_MAX: usize = 5000;
const PING_EVERY: Duration = Duration::from_secs(30);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WsQuery {
    last_event_id: Option<i64>,
}

pub async fn handler(
    State(st): State<AppState>,
    q: Result<Query<WsQuery>, QueryRejection>,
    ws: WebSocketUpgrade,
) -> Response {
    let from = match q {
        Ok(q) => q.0.last_event_id,
        Err(e) => return ApiError::from(e).into_response(),
    };
    ws.on_upgrade(move |socket| async move {
        if let Err(e) = serve(st.core, socket, from).await {
            tracing::debug!("websocket encerrado: {e}");
        }
    })
}

async fn send(socket: &mut WebSocket, msg: &ServerMessage) -> anyhow::Result<()> {
    let text = serde_json::to_string(msg)?;
    socket.send(Message::Text(text.into())).await?;
    Ok(())
}

async fn serve(core: Core, mut socket: WebSocket, from: Option<i64>) -> anyhow::Result<()> {
    // Assina antes de ler o banco, para não perder nada entre o replay e o ao vivo.
    let mut rx = core.bus.subscribe();
    let head = core.last_event_id().await?;
    send(
        &mut socket,
        &ServerMessage::Hello {
            last_event_id: head,
        },
    )
    .await?;

    // Maior id já enviado: evita repetir no ao vivo o que o replay mandou.
    let mut sent = 0;
    if let Some(mut after) = from {
        let mut count = 0;
        while after < head {
            let page = core.list_events_after(after, REPLAY_PAGE).await?;
            let Some(last) = page.last().map(|e| e.id) else {
                break;
            };
            count += page.len();
            if count > REPLAY_MAX {
                send(&mut socket, &ServerMessage::Resync).await?;
                break;
            }
            for event in page {
                sent = event.id;
                send(
                    &mut socket,
                    &ServerMessage::SessionEvent {
                        event: event.into(),
                    },
                )
                .await?;
            }
            after = last;
        }
    }

    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await; // o primeiro tick é imediato
    loop {
        tokio::select! {
            ev = rx.recv() => {
                let msg = match ev {
                    Ok(ev) => match &*ev {
                        ServerEvent::WorkspaceUpdated(w) => {
                            ServerMessage::WorkspaceUpdated { workspace: w.clone().into() }
                        }
                        ServerEvent::SessionUpdated(s) => match session_view(&core, s.clone()).await {
                            Ok(session) => ServerMessage::SessionUpdated { session },
                            Err(e) => {
                                tracing::warn!("não montei session.updated: {e:?}");
                                ServerMessage::Resync
                            }
                        },
                        ServerEvent::SessionEvent(e) => {
                            if e.id <= sent {
                                continue;
                            }
                            ServerMessage::SessionEvent { event: e.clone().into() }
                        }
                        ServerEvent::SessionDelta { session_id, text } => ServerMessage::SessionDelta {
                            session_id: session_id.clone(),
                            text: text.clone(),
                        },
                        ServerEvent::SessionUsage { session_id, context, limits } => {
                            ServerMessage::SessionUsage {
                                session_id: session_id.clone(),
                                context_tokens: context.tokens,
                                context_window: context.window,
                                limits: limits.map(Into::into),
                            }
                        }
                        ServerEvent::RoutinesChanged => ServerMessage::RoutinesChanged,
                        ServerEvent::CharactersChanged => ServerMessage::CharactersChanged,
                        ServerEvent::SectionsChanged(list) => ServerMessage::SectionsChanged {
                            sections: list.iter().cloned().map(Into::into).collect(),
                        },
                    },
                    Err(RecvError::Lagged(_)) => ServerMessage::Resync,
                    Err(RecvError::Closed) => break,
                };
                send(&mut socket, &msg).await?;
            }
            incoming = socket.recv() => match incoming {
                // o cliente não manda comandos; só nos importa quando ele sai
                Some(Ok(Message::Close(_))) | None => break,
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(e.into()),
            },
            _ = ping.tick() => socket.send(Message::Ping(Vec::new().into())).await?,
        }
    }
    Ok(())
}
