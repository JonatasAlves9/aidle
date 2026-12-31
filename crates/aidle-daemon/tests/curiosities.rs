// SPDX-License-Identifier: AGPL-3.0-or-later

//! As curiosidades do mascote: a fonte é um servidor local, nunca a rede de verdade.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;
use common::env_with;

const FEED: &str = r#"{"events":[{"text":"Algo aconteceu.","year":1999}],
    "births":[{"text":"Alguém nasceu.","year":1950}]}"#;

/// Uma fonte que responde `status` e conta quantas vezes foi chamada.
async fn source(status: StatusCode) -> (String, Arc<AtomicUsize>) {
    let hits = Arc::new(AtomicUsize::new(0));
    let count = hits.clone();
    let app = Router::new().route(
        "/{lang}/{month}/{day}",
        get(move || {
            let count = count.clone();
            async move {
                count.fetch_add(1, Ordering::SeqCst);
                (status, FEED)
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}/{{lang}}/{{month}}/{{day}}"), hits)
}

#[tokio::test]
async fn busca_uma_vez_por_dia_e_idioma() {
    let (url, hits) = source(StatusCode::OK).await;
    let e = env_with(|c| c.curiosities_url = Some(url));

    let a = e.core.curiosities("pt", 12, 31).await.unwrap();
    assert_eq!(a.len(), 1, "só o acontecimento, não o nascimento");
    assert_eq!(a[0].year, Some(1999));
    e.core.curiosities("pt", 12, 31).await.unwrap();
    assert_eq!(hits.load(Ordering::SeqCst), 1, "a segunda vem do cache");

    e.core.curiosities("en", 12, 31).await.unwrap();
    e.core.curiosities("pt", 1, 1).await.unwrap();
    assert_eq!(
        hits.load(Ordering::SeqCst),
        3,
        "outro idioma ou dia busca de novo"
    );
}

#[tokio::test]
async fn falha_da_fonte_vira_erro_e_nao_insiste() {
    let (url, hits) = source(StatusCode::INTERNAL_SERVER_ERROR).await;
    let e = env_with(|c| c.curiosities_url = Some(url));

    assert!(e.core.curiosities("pt", 12, 31).await.is_err());
    assert!(e.core.curiosities("pt", 12, 31).await.is_err());
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "a falha também fica guardada um tempo"
    );
}

#[tokio::test]
async fn desligado_nao_chama_a_rede() {
    let e = env_with(|_| {});
    assert!(e.core.curiosities("pt", 12, 31).await.unwrap().is_empty());
}

#[tokio::test]
async fn recusa_idioma_e_data_invalidos() {
    let e = env_with(|_| {});
    assert!(e.core.curiosities("../x", 12, 31).await.is_err());
    assert!(e.core.curiosities("pt", 13, 1).await.is_err());
    assert!(e.core.curiosities("pt", 2, 0).await.is_err());
}
