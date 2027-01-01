// SPDX-License-Identifier: AGPL-3.0-or-later

//! API local: REST para comandos e consultas, WebSocket para eventos.

mod auth;
mod dto;
mod error;
mod remote;
mod routes;
mod terminal_ws;
mod ws;

use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router, middleware};
use serde::Serialize;

pub use auth::load_or_create_token;
pub(crate) use auth::same;
pub use remote::Remote;

use crate::core::Core;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Health {
    pub status: &'static str,
    pub version: &'static str,
}

async fn health() -> Json<Health> {
    Json(Health {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
    })
}

#[derive(Clone)]
pub(crate) struct AppState {
    pub core: Core,
    pub token: Arc<str>,
    pub remote: Arc<Remote>,
    pub scope: Scope,
}

/// Qual dos dois servidores atende o pedido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    /// `127.0.0.1`: token principal, `Host` de loopback.
    Local,
    /// Celulares pareados: só token de dispositivo.
    Remote,
}

/// Monta o roteador da API local. Tudo, menos `/health`, exige o `token`.
pub fn router(core: Core, token: impl Into<Arc<str>>) -> Router {
    let remote = Remote::load(&core.config.data_dir);
    router_with(core, token, remote)
}

/// Como [`router`], com o estado do acesso remoto de quem chama (para religá-lo ao iniciar).
pub fn router_with(core: Core, token: impl Into<Arc<str>>, remote: Arc<Remote>) -> Router {
    let state = AppState {
        core,
        token: token.into(),
        remote,
        scope: Scope::Local,
    };
    api_routes()
        .merge(remote::admin_routes())
        .layer(middleware::from_fn_with_state(state.clone(), auth::guard))
        .with_state(state)
}

/// O servidor dos celulares: a mesma API, mais `/pair`, sem as rotas de administração.
pub(crate) fn remote_router(core: Core, remote: Arc<Remote>) -> Router {
    let state = AppState {
        core,
        token: "".into(),
        remote,
        scope: Scope::Remote,
    };
    api_routes()
        .merge(remote::pair_route())
        .layer(middleware::from_fn_with_state(state.clone(), auth::guard))
        .with_state(state)
}

fn api_routes() -> Router<AppState> {
    use routes as r;
    Router::new()
        .route("/health", get(health))
        .route("/snapshot", get(r::snapshot))
        .route("/requirements", get(r::requirements))
        .route("/ws", get(ws::handler))
        .route("/history", get(r::history))
        .route("/search", get(r::search))
        .route("/mcp", post(r::mcp))
        .route("/conductor", post(r::conductor))
        .route("/curiosities", get(r::curiosities))
        .route("/characters", get(r::list_characters))
        .route(
            "/characters/active",
            get(r::active_character).put(r::set_active_character),
        )
        .route(
            "/characters/{id}",
            get(r::get_character)
                .put(r::save_character)
                .delete(r::delete_character),
        )
        .route("/characters/{id}/export", post(r::export_character))
        .route("/sections", post(r::create_section))
        .route(
            "/sections/{id}",
            patch(r::rename_section).delete(r::delete_section),
        )
        .route("/routines", get(r::list_routines).post(r::create_routine))
        .route(
            "/routines/{id}",
            patch(r::update_routine).delete(r::delete_routine),
        )
        .route("/routines/{id}/run", post(r::run_routine))
        .route("/routines/{id}/runs", get(r::list_routine_runs))
        .route(
            "/repositories",
            get(r::list_repositories).post(r::register_repository),
        )
        .route(
            "/repositories/{id}",
            get(r::get_repository)
                .patch(r::update_repository)
                .delete(r::delete_repository),
        )
        .route("/repositories/{id}/branches", get(r::list_branches))
        .route(
            "/workspaces",
            get(r::list_workspaces).post(r::create_workspace),
        )
        .route(
            "/workspaces/{id}",
            get(r::get_workspace).patch(r::update_workspace),
        )
        .route("/editors", get(r::list_editors))
        .route("/workspaces/{id}/open", post(r::open_workspace))
        .route("/workspaces/{id}/catalog", get(r::workspace_catalog))
        .route("/workspaces/{id}/mcp", post(r::add_mcp_server))
        .route("/workspaces/{id}/mcp/{name}", delete(r::remove_mcp_server))
        .route("/workspaces/{id}/changes", get(r::workspace_changes))
        .route("/workspaces/{id}/diff", get(r::workspace_diff))
        .route("/workspaces/{id}/files", get(r::workspace_files))
        .route("/workspaces/{id}/file", get(r::workspace_file))
        .route("/workspaces/{id}/artifacts", get(r::workspace_artifacts))
        .route(
            "/workspaces/{id}/artifacts/export",
            post(r::export_artifact),
        )
        .route(
            "/workspaces/{id}/attachments",
            post(r::add_attachment).layer(DefaultBodyLimit::max(crate::attachments::MAX_BYTES)),
        )
        .route("/workspaces/{id}/retry-setup", post(r::retry_setup))
        .route("/workspaces/{id}/archive", post(r::archive_workspace))
        .route("/workspaces/{id}/continue", post(r::continue_workspace))
        .route(
            "/workspaces/{id}/pr",
            get(r::pull_request).post(r::create_pull_request),
        )
        .route("/workspaces/{id}/pr/push", post(r::push_pull_request))
        .route("/workspaces/{id}/pr/merge", post(r::merge_pull_request))
        .route("/workspaces/{id}/setup-log", get(r::setup_log))
        .route("/workspaces/{id}/config", get(r::workspace_config))
        .route(
            "/workspaces/{id}/config/trust",
            post(r::trust_workspace_config),
        )
        .route(
            "/workspaces/{id}/terminals",
            get(r::list_terminals).post(r::create_terminal),
        )
        .route("/terminals/{id}", delete(r::delete_terminal))
        .route("/terminals/{id}/stop", post(r::stop_terminal))
        .route("/terminals/{id}/ws", get(terminal_ws::handler))
        .route(
            "/workspaces/{id}/sessions",
            get(r::list_sessions).post(r::create_session),
        )
        .route(
            "/sessions/{id}",
            get(r::get_session)
                .patch(r::update_session)
                .delete(r::delete_session),
        )
        .route("/sessions/{id}/messages", post(r::send_message))
        .route("/sessions/{id}/cancel", post(r::cancel_session))
        .route(
            "/sessions/{id}/permissions/{request_id}",
            post(r::respond_permission),
        )
        .route("/sessions/{id}/events", get(r::list_events))
}
