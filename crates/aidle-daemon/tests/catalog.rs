// SPDX-License-Identifier: AGPL-3.0-or-later

//! Catálogo do agente e servidores MCP, com o agente falso.

mod common;

use std::net::SocketAddr;

use aidle_daemon::router;
use aidle_store::WorkspaceState;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

async fn call(
    addr: SocketAddr,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut req = reqwest::Client::new()
        .request(method, format!("http://{addr}{path}"))
        .bearer_auth("t");
    if let Some(b) = body {
        req = req.json(&b);
    }
    let res = req.send().await.unwrap();
    let status = res.status();
    let text = res.text().await.unwrap();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

fn names(list: &Value) -> Vec<&str> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn catalogo_e_servidores_mcp() {
    let env = common::env();
    let mut rx = env.core.bus.subscribe();
    let repo = env.core.register_repository(&env.repo_path).await.unwrap();
    let ws = env
        .core
        .create_workspace(aidle_daemon::NewWorkspaceRequest {
            repository_id: repo.id,
            name: None,
            base_branch: None,
            branch: None,
        })
        .await
        .unwrap();
    common::wait_workspace(&mut rx, &ws.id, &[WorkspaceState::Ready]).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let app = listener.local_addr().unwrap();
    let routes = router(env.core.clone(), "t");
    tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
    let catalog = format!("/workspaces/{}/catalog", ws.id);
    let mcp = format!("/workspaces/{}/mcp", ws.id);

    let (status, got) = call(app, Method::GET, &catalog, None).await;
    assert_eq!(status, StatusCode::OK, "{got}");
    // comandos internos e os que a UI já cobre ficam de fora
    assert_eq!(names(&got["commands"]), ["compact"]);
    assert_eq!(names(&got["agents"]), ["Explore"]);
    assert_eq!(got["mcpServers"][0]["tools"], 1);
    // limites e login, sem nenhum turno
    assert_eq!(got["limits"], json!({"fiveHour": 0.25, "sevenDay": 0.5}));
    assert_eq!(got["subscription"], true);

    let server = json!({"name": "docs", "scope": "local", "transport": "http",
        "url": "https://example.com/mcp", "values": {"Authorization": "Bearer segredo"}});
    let (status, got) = call(app, Method::POST, &mcp, Some(server.clone())).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{got}");

    // aparece sem pedir atualização, e sem a configuração (que tem o segredo)
    let (_, got) = call(app, Method::GET, &catalog, None).await;
    assert_eq!(names(&got["mcpServers"]), ["fake", "docs"]);
    assert!(!got.to_string().contains("segredo"));

    // o erro da CLI chega a quem pediu
    let (status, got) = call(app, Method::POST, &mcp, Some(server)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        got["error"]["message"]
            .as_str()
            .unwrap()
            .contains("already exists")
    );

    for bad in [
        json!({"name": "--scope", "scope": "user", "transport": "stdio", "command": "npx"}),
        json!({"name": "x", "scope": "user", "transport": "http"}),
    ] {
        let (status, _) = call(app, Method::POST, &mcp, Some(bad)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    // um servidor lento não segura os comandos: vem o que já se sabe, e o resto depois
    let slow = std::path::Path::new(&ws.path).join(".fake-slow-mcp");
    std::fs::write(&slow, "").unwrap();
    let again = format!("{catalog}?refresh=true");
    let (_, got) = call(app, Method::GET, &again, None).await;
    assert_eq!(got["complete"], false, "{got}");
    assert_eq!(names(&got["commands"]), ["compact"]);
    std::fs::remove_file(&slow).unwrap();
    let done = async {
        loop {
            let (_, got) = call(app, Method::GET, &catalog, None).await;
            if got["complete"] == true {
                return got;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    };
    let got = tokio::time::timeout(std::time::Duration::from_secs(20), done)
        .await
        .unwrap();
    assert_eq!(names(&got["mcpServers"]), ["fake", "docs"]);

    let (status, _) = call(
        app,
        Method::DELETE,
        &format!("{mcp}/docs?scope=local"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, got) = call(app, Method::GET, &catalog, None).await;
    assert_eq!(names(&got["mcpServers"]), ["fake"]);
}
