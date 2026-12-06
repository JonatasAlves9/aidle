//! Núcleo do daemon do Aidle: orquestra store, git e agentes, e expõe a API local.

mod bus;
mod config;
mod core;
mod error;
mod sessions;
mod workspaces;

use axum::{Json, Router, routing::get};
use serde::Serialize;

pub use aidle_agent::PermissionDecision;
pub use bus::{Bus, ServerEvent};
pub use config::Config;
pub use core::Core;
pub use error::{CoreError, Result};
pub use sessions::NewSessionRequest;
pub use workspaces::{ArchiveOutcome, NewWorkspaceRequest, SETUP_STEPS};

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

/// Monta o roteador da API local.
pub fn router() -> Router {
    Router::new().route("/health", get(health))
}
