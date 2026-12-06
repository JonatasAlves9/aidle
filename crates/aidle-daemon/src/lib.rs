//! Núcleo do daemon do Aidle.
//!
//! Neste marco (M0) só existe o servidor HTTP com `/health`, para validar
//! build, testes e CI nos três sistemas operacionais.

use axum::{Json, Router, routing::get};
use serde::Serialize;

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
