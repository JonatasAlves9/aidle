// SPDX-License-Identifier: AGPL-3.0-or-later

//! Acesso remoto: ligar, parear um celular, usar o token dele e revogá-lo.

mod common;

use common::env;
use reqwest::StatusCode;
use serde_json::{Value, json};

const TOKEN: &str = "token-de-teste-0123456789abcdef0123456789";

#[tokio::test]
async fn pareia_usa_e_revoga_um_dispositivo() {
    let env = env();
    let local = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let local_url = format!("http://{}", local.local_addr().unwrap());
    let router = aidle_daemon::router_with(
        env.core.clone(),
        TOKEN,
        // porta livre qualquer, para o teste não brigar com um daemon de verdade
        aidle_daemon::Remote::load_on(&env.core.config.data_dir, 0),
    );
    tokio::spawn(async move { axum::serve(local, router).await.unwrap() });
    let http = reqwest::Client::new();
    let admin = |path: &str| http.get(format!("{local_url}{path}")).bearer_auth(TOKEN);

    // desligado: não há como gerar código
    let r = http
        .post(format!("{local_url}/remote/pairing"))
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::CONFLICT);

    // só a rede local (o Tailscale não entra no teste)
    let r = http
        .put(format!("{local_url}/remote"))
        .bearer_auth(TOKEN)
        .json(&json!({"lan": true}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let status: Value = r.json().await.unwrap();
    assert_eq!(status["running"], true);
    let remote_url = format!("http://127.0.0.1:{}", status["port"]);

    let pairing: Value = http
        .post(format!("{local_url}/remote/pairing"))
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let code = pairing["code"].as_str().unwrap();

    // sem token, e com o token principal, o servidor remoto recusa
    let get = |token: Option<&str>| {
        let mut req = http.get(format!("{remote_url}/snapshot"));
        if let Some(t) = token {
            req = req.bearer_auth(t);
        }
        req.send()
    };
    assert_eq!(get(None).await.unwrap().status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        get(Some(TOKEN)).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );

    // código errado não pareia; o certo troca por um token
    let pair = |code: &str| {
        http.post(format!("{remote_url}/pair"))
            .json(&json!({"code": code, "name": "iPhone do teste"}))
            .send()
    };
    assert_eq!(
        pair("ZZZZZZZZ").await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    let paired: Value = pair(code).await.unwrap().json().await.unwrap();
    let device_token = paired["token"].as_str().unwrap().to_string();
    let device_id = paired["device_id"].as_str().unwrap().to_string();
    assert_eq!(pair(code).await.unwrap().status(), StatusCode::FORBIDDEN);

    // o token do dispositivo abre a API, mas não a administração
    assert_eq!(
        get(Some(&device_token)).await.unwrap().status(),
        StatusCode::OK
    );
    let r = http
        .get(format!("{remote_url}/remote"))
        .bearer_auth(&device_token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    // e o token do dispositivo não vale no servidor local
    let r = http
        .get(format!("{local_url}/snapshot"))
        .bearer_auth(&device_token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);

    // o dispositivo aparece na lista, sem o token
    let status: Value = admin("/remote").send().await.unwrap().json().await.unwrap();
    assert_eq!(status["devices"][0]["name"], "iPhone do teste");
    assert!(status["devices"][0].get("token").is_none());

    // revogado, deixa de valer
    let r = http
        .delete(format!("{local_url}/remote/devices/{device_id}"))
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        get(Some(&device_token)).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );

    // desligado, o servidor remoto recusa tudo
    http.put(format!("{local_url}/remote"))
        .bearer_auth(TOKEN)
        .json(&json!({"lan": false, "tailscale": false}))
        .send()
        .await
        .unwrap();
    match get(Some(&device_token)).await {
        Err(_) => {}                                            // porta fechada
        Ok(r) => assert_eq!(r.status(), StatusCode::FORBIDDEN), // conexão que já estava aberta
    }
}
