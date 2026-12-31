// SPDX-License-Identifier: AGPL-3.0-or-later

//! A API de ponta a ponta: servidor real numa porta livre, HTTP e WebSocket, com o agente falso.

mod common;

use std::net::SocketAddr;
use std::time::Duration;

use common::{Env, env};
use futures_util::StreamExt;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

const TOKEN: &str = "token-de-teste-0123456789abcdef0123456789";

struct Api {
    env: Env,
    addr: SocketAddr,
    http: reqwest::Client,
}

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn serve() -> Api {
    let env = env();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = aidle_daemon::router(env.core.clone(), TOKEN);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    Api {
        env,
        addr,
        http: reqwest::Client::new(),
    }
}

impl Api {
    fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }

    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let mut req = self.http.request(method, self.url(path)).bearer_auth(TOKEN);
        if let Some(b) = body {
            req = req.json(&b);
        }
        let res = req.send().await.unwrap();
        let status = res.status();
        let text = res.text().await.unwrap();
        let value = if text.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text).unwrap_or(Value::String(text))
        };
        (status, value)
    }

    async fn get(&self, path: &str) -> (StatusCode, Value) {
        self.call(Method::GET, path, None).await
    }
    async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, Some(body)).await
    }
    async fn patch(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, Some(body)).await
    }

    async fn ws(&self, query: &str) -> Ws {
        let url = format!("ws://{}/ws?token={TOKEN}{query}", self.addr);
        tokio_tungstenite::connect_async(url).await.unwrap().0
    }

    async fn register_repo(&self) -> String {
        let (st, repo) = self
            .post("/repositories", json!({"path": self.env.repo_path}))
            .await;
        assert_eq!(st, StatusCode::CREATED, "{repo}");
        repo["id"].as_str().unwrap().to_string()
    }
}

async fn recv(ws: &mut Ws) -> Value {
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(30), ws.next())
            .await
            .expect("timeout no websocket")
            .expect("websocket fechou")
            .unwrap();
        if let Message::Text(t) = msg {
            return serde_json::from_str(&t).unwrap();
        }
    }
}

/// Lê mensagens até `pred` acertar; devolve todas, inclusive a que acertou.
async fn until(ws: &mut Ws, pred: impl Fn(&Value) -> bool) -> Vec<Value> {
    let mut seen = vec![];
    loop {
        let m = recv(ws).await;
        let done = pred(&m);
        seen.push(m);
        if done {
            return seen;
        }
    }
}

/// Fim de um turno: o evento `usage` e o `idle` que vem depois dele. (Só `idle` não basta:
/// criar ou alterar a sessão também publica `session.updated` com `idle`.)
async fn finish_turn(ws: &mut Ws) -> Vec<Value> {
    let mut seen = until(ws, |m| {
        m["type"] == "session.event" && m["event"]["type"] == "usage"
    })
    .await;
    seen.extend(until(ws, session_in("idle")).await);
    seen
}

fn session_in(state: &'static str) -> impl Fn(&Value) -> bool {
    move |m| m["type"] == "session.updated" && m["session"]["state"] == state
}

fn workspace_in(state: &'static str) -> impl Fn(&Value) -> bool {
    move |m| m["type"] == "workspace.updated" && m["workspace"]["state"] == state
}

#[tokio::test]
async fn health_e_aberto_o_resto_exige_token() {
    let api = serve().await;
    let health: Value = api
        .http
        .get(api.url("/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["status"], "ok");
    assert_eq!(health["version"], env!("CARGO_PKG_VERSION"));

    let sem = api.http.get(api.url("/snapshot")).send().await.unwrap();
    assert_eq!(sem.status(), StatusCode::UNAUTHORIZED);
    let errado = api
        .http
        .get(api.url("/snapshot"))
        .bearer_auth("outro")
        .send()
        .await
        .unwrap();
    assert_eq!(errado.status(), StatusCode::UNAUTHORIZED);
    // `?token=` só vale no WebSocket
    let query = api
        .http
        .get(api.url(&format!("/snapshot?token={TOKEN}")))
        .send()
        .await
        .unwrap();
    assert_eq!(query.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(api.get("/snapshot").await.0, StatusCode::OK);

    let base = format!("ws://{}/ws", api.addr);
    assert!(tokio_tungstenite::connect_async(&base).await.is_err());
    assert!(
        tokio_tungstenite::connect_async(format!("{base}?token=errado"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn recusa_host_e_origin_de_fora() {
    let api = serve().await;
    let req = |h: &str, v: &str| {
        api.http
            .get(api.url("/snapshot"))
            .bearer_auth(TOKEN)
            .header(h, v)
            .send()
    };
    // DNS rebinding: o nome do atacante resolve para 127.0.0.1
    assert_eq!(
        req("host", "evil.example").await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        req("origin", "https://evil.example")
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    // outra página em localhost também não: só a própria origem
    assert_eq!(
        req("origin", "http://localhost:5173")
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        req("origin", &format!("http://{}", api.addr))
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
}

#[tokio::test]
async fn repositorios_e_erros() {
    let api = serve().await;
    let id = api.register_repo().await;

    let (st, list) = api.get("/repositories").await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(list[0]["name"], "meu-repo");
    assert_eq!(list[0]["defaultBranch"], "main");

    let (st, e) = api
        .post("/repositories", json!({"path": api.env.repo_path}))
        .await;
    assert_eq!(
        (st, e["error"]["code"].as_str()),
        (StatusCode::CONFLICT, Some("conflict"))
    );
    let (st, _) = api.post("/repositories", json!({"path": "relativo"})).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, e) = api.post("/repositories", json!({"caminho": "/x"})).await;
    assert!(st.is_client_error());
    assert_eq!(e["error"]["code"], "invalid");

    // PATCH: ausente mantém, `null` apaga
    let path = format!("/repositories/{id}");
    let (_, r) = api
        .patch(
            &path,
            json!({"setupScript": "echo oi", "copyFiles": [".env"]}),
        )
        .await;
    assert_eq!(r["setupScript"], "echo oi");
    let (_, r) = api.patch(&path, json!({"runScript": "echo run"})).await;
    assert_eq!(r["setupScript"], "echo oi");
    let (_, r) = api.patch(&path, json!({"setupScript": null})).await;
    assert_eq!(r["setupScript"], Value::Null);
    assert_eq!(r["runScript"], "echo run");
    assert_eq!(r["copyFiles"], json!([".env"]));

    assert_eq!(api.get("/repositories/nada").await.0, StatusCode::NOT_FOUND);
    assert_eq!(api.get("/workspaces/nada").await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        api.get("/sessions/nada/events").await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        api.get("/workspaces/nada/sessions").await.0,
        StatusCode::NOT_FOUND
    );
    let (st, _) = api.call(Method::DELETE, &path, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    assert_eq!(api.get("/repositories").await.1, json!([]));
}

#[tokio::test]
async fn lista_as_branches_do_repositorio() {
    let api = serve().await;
    common::git(&api.env.repo_path, &["branch", "develop"]);
    let id = api.register_repo().await;
    let (status, branches) = api.get(&format!("/repositories/{id}/branches")).await;
    assert_eq!(
        (status, branches),
        (StatusCode::OK, json!(["develop", "main"]))
    );
    let (status, _) = api.get("/repositories/nada/branches").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn fluxo_completo_com_eventos_ao_vivo() {
    let api = serve().await;
    let repo = api.register_repo().await;
    let mut ws = api.ws("").await;
    assert_eq!(
        recv(&mut ws).await,
        json!({"type": "hello", "lastEventId": 0})
    );

    // workspace: 202 e o progresso chega pelo WebSocket
    let (st, w) = api
        .post(
            "/workspaces",
            json!({"repositoryId": repo, "name": "lisbon"}),
        )
        .await;
    assert_eq!(st, StatusCode::ACCEPTED, "{w}");
    assert_eq!(
        (w["state"].as_str(), w["setup"]["done"].as_i64()),
        (Some("creating"), Some(0))
    );
    assert_eq!(w["setup"]["steps"].as_array().unwrap().len(), 3);
    let wid = w["id"].as_str().unwrap().to_string();
    until(&mut ws, workspace_in("ready")).await;

    // sessão
    let (st, s) = api
        .post(
            &format!("/workspaces/{wid}/sessions"),
            json!({"title": "Teste"}),
        )
        .await;
    assert_eq!(st, StatusCode::CREATED, "{s}");
    assert_eq!(
        (s["state"].as_str(), s["permissionMode"].as_str()),
        (Some("idle"), Some("ask"))
    );
    let sid = s["id"].as_str().unwrap().to_string();

    // mensagem que pede permissão
    let messages = format!("/sessions/{sid}/messages");
    assert_eq!(
        api.post(&messages, json!({"text": " "})).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        api.post(&messages, json!({"text": "tool touch a"})).await.0,
        StatusCode::ACCEPTED
    );
    let seen = until(&mut ws, session_in("waiting_for_user")).await;
    let pending = &seen.last().unwrap()["session"]["pendingPermissions"][0];
    assert_eq!(pending["payload"]["toolName"], "Bash");
    let request_id = pending["payload"]["requestId"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        api.post(&messages, json!({"text": "oi"})).await.0,
        StatusCode::CONFLICT
    );

    // negar
    let perm = format!("/sessions/{sid}/permissions/{request_id}");
    assert!(
        api.post(&perm, json!({"decision": "talvez"}))
            .await
            .0
            .is_client_error()
    );
    let (st, _) = api
        .post(&perm, json!({"decision": "deny", "message": "não"}))
        .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let seen = until(&mut ws, session_in("idle")).await;
    assert!(
        seen.iter()
            .any(|m| m["type"] == "session.delta" && m["sessionId"] == sid.as_str())
    );
    let types: Vec<&str> = seen
        .iter()
        .filter(|m| m["type"] == "session.event")
        .map(|m| m["event"]["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        types,
        [
            "permission_resolved",
            "tool_result",
            "assistant_message",
            "usage"
        ]
    );
    assert_eq!(
        api.post(&perm, json!({"decision": "allow"})).await.0,
        StatusCode::NOT_FOUND
    );

    // histórico paginado
    let events = format!("/sessions/{sid}/events");
    let (_, all) = api.get(&events).await;
    assert_eq!(all.as_array().unwrap().len(), 7);
    assert_eq!(all[0]["type"], "user_message");
    let (_, page) = api
        .get(&format!("{events}?afterId={}&limit=2", all[1]["id"]))
        .await;
    assert_eq!(page.as_array().unwrap().len(), 2);
    assert_eq!(page[0]["id"], all[2]["id"]);

    // snapshot
    let (_, snap) = api.get("/snapshot").await;
    assert_eq!(snap["lastEventId"], all[6]["id"]);
    assert_eq!(snap["repositories"].as_array().unwrap().len(), 1);
    assert_eq!(snap["workspaces"][0]["state"], "ready");
    assert!((snap["sessions"][0]["costUsd"].as_f64().unwrap() - 0.01).abs() < 1e-9);
    assert_eq!(snap["sessions"][0]["pendingPermissions"], json!([]));

    // status do quadro, modelo e título
    let (_, w) = api
        .patch(&format!("/workspaces/{wid}"), json!({"status": "review"}))
        .await;
    assert_eq!(w["status"], "review");
    let session = format!("/sessions/{sid}");
    let (_, s) = api.patch(&session, json!({"model": "claude-x"})).await;
    assert_eq!(
        (s["model"].as_str(), s["title"].as_str()),
        (Some("claude-x"), Some("Teste"))
    );
    let (_, s) = api.patch(&session, json!({"model": null})).await;
    assert_eq!(s["model"], Value::Null);

    // cancelar
    api.post(&messages, json!({"text": "slow"})).await;
    until(&mut ws, |m| {
        m["type"] == "session.event" && m["event"]["type"] == "assistant_message"
    })
    .await;
    let (st, _) = api
        .call(Method::POST, &format!("{session}/cancel"), None)
        .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    until(&mut ws, session_in("idle")).await;

    // arquivar (sem corpo)
    let (st, a) = api
        .call(Method::POST, &format!("/workspaces/{wid}/archive"), None)
        .await;
    assert_eq!(st, StatusCode::OK, "{a}");
    assert_eq!(a["workspace"]["state"], "archived");
    assert_eq!(a["warning"], Value::Null);
    let (_, snap) = api.get("/snapshot").await;
    assert_eq!(snap["workspaces"], json!([]));
    assert_eq!(snap["sessions"], json!([]));
    let (_, all) = api.get("/workspaces?includeArchived=true").await;
    assert_eq!(all.as_array().unwrap().len(), 1);
    assert_eq!(
        api.post(&messages, json!({"text": "oi"})).await.0,
        StatusCode::CONFLICT
    );
}

#[tokio::test]
async fn reconexao_reenvia_os_eventos_perdidos() {
    let api = serve().await;
    let repo = api.register_repo().await;
    let mut ws = api.ws("").await;
    let (_, w) = api.post("/workspaces", json!({"repositoryId": repo})).await;
    until(&mut ws, workspace_in("ready")).await;
    let wid = w["id"].as_str().unwrap();
    let (_, s) = api
        .post(&format!("/workspaces/{wid}/sessions"), json!({}))
        .await;
    let sid = s["id"].as_str().unwrap();
    api.post(
        &format!("/sessions/{sid}/messages"),
        json!({"text": "echo oi"}),
    )
    .await;
    finish_turn(&mut ws).await;
    drop(ws);

    let (_, all) = api.get(&format!("/sessions/{sid}/events")).await;
    let ids: Vec<i64> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids.len(), 3);

    // reconecta tendo visto só o primeiro
    let mut ws = api.ws(&format!("&lastEventId={}", ids[0])).await;
    assert_eq!(
        recv(&mut ws).await,
        json!({"type": "hello", "lastEventId": ids[2]})
    );
    for expected in &ids[1..] {
        let m = recv(&mut ws).await;
        assert_eq!(
            (m["type"].as_str(), m["event"]["id"].as_i64()),
            (Some("session.event"), Some(*expected))
        );
    }
    // e segue ao vivo, sem repetir
    api.post(
        &format!("/sessions/{sid}/messages"),
        json!({"text": "echo mais"}),
    )
    .await;
    let seen = finish_turn(&mut ws).await;
    let live: Vec<i64> = seen
        .iter()
        .filter(|m| m["type"] == "session.event")
        .map(|m| m["event"]["id"].as_i64().unwrap())
        .collect();
    assert_eq!(live.len(), 3);
    assert!(live.iter().all(|id| *id > ids[2]));
}

#[tokio::test]
async fn mudancas_arquivos_e_artifacts_do_workspace() {
    let api = serve().await;
    let repo = api.register_repo().await;
    let mut ws_events = api.ws("").await;
    let (_, ws) = api
        .post(
            "/workspaces",
            json!({"repositoryId": repo, "name": "tokyo"}),
        )
        .await;
    let id = ws["id"].as_str().unwrap().to_string();
    until(&mut ws_events, workspace_in("ready")).await;
    let dir = std::path::PathBuf::from(ws["path"].as_str().unwrap());
    std::fs::write(dir.join("README.md"), "oi\ntchau\n").unwrap();
    std::fs::create_dir_all(dir.join(".context")).unwrap();
    std::fs::write(dir.join(".context/plano.md"), "# Plano").unwrap();

    let (_, changes) = api.get(&format!("/workspaces/{id}/changes")).await;
    assert_eq!(changes.as_array().unwrap().len(), 1, "{changes}");
    assert_eq!(changes[0]["path"], "README.md");
    assert_eq!(changes[0]["additions"], 1);
    let (_, diff) = api
        .get(&format!("/workspaces/{id}/diff?path=README.md"))
        .await;
    assert!(diff["patch"].as_str().unwrap().contains("+tchau"), "{diff}");
    let (_, files) = api.get(&format!("/workspaces/{id}/files")).await;
    assert_eq!(files, json!(["README.md"]));
    let (_, artifacts) = api.get(&format!("/workspaces/{id}/artifacts")).await;
    assert_eq!(artifacts[0]["path"], ".context/plano.md");
    let (_, file) = api
        .get(&format!("/workspaces/{id}/file?path=.context/plano.md"))
        .await;
    assert_eq!(
        (&file["encoding"], &file["content"]),
        (&json!("utf8"), &json!("# Plano"))
    );

    // nada fora do worktree
    for bad in ["../../x", "/etc/hosts"] {
        let (status, _) = api.get(&format!("/workspaces/{id}/file?path={bad}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
    #[cfg(unix)]
    {
        let secret = api.env.repo_path.join("README.md");
        std::os::unix::fs::symlink(secret, dir.join("atalho")).unwrap();
        let (status, _) = api.get(&format!("/workspaces/{id}/file?path=atalho")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn anexos_ficam_no_worktree_e_fora_do_git() {
    let api = serve().await;
    let repo = api.register_repo().await;
    let mut ws_events = api.ws("").await;
    let (_, ws) = api
        .post(
            "/workspaces",
            json!({"repositoryId": repo, "name": "kyoto"}),
        )
        .await;
    let id = ws["id"].as_str().unwrap().to_string();
    until(&mut ws_events, workspace_in("ready")).await;
    let dir = std::path::PathBuf::from(ws["path"].as_str().unwrap());
    let upload = |name: &str, data: Vec<u8>| {
        api.http
            .post(api.url(&format!("/workspaces/{id}/attachments?name={name}")))
            .bearer_auth(TOKEN)
            .body(data)
            .send()
    };

    // acima do limite padrão do axum (2 MB), dentro do nosso
    let res = upload("..%2F..%2Ftela.png", vec![7; 3 * 1024 * 1024])
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let saved: Value = serde_json::from_str(&res.text().await.unwrap()).unwrap();
    let path = saved["path"].as_str().unwrap();
    assert!(
        path.starts_with(".context/attachments/") && path.ends_with("/tela.png"),
        "{path}"
    );
    assert_eq!(
        std::fs::read(dir.join(path)).unwrap().len(),
        3 * 1024 * 1024
    );

    let res = upload("grande.bin", vec![0; 11 * 1024 * 1024])
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // não sujam o worktree nem aparecem como artifacts
    let status = std::process::Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&status.stdout), "");
    let (_, artifacts) = api.get(&format!("/workspaces/{id}/artifacts")).await;
    assert_eq!(artifacts, json!([]));
}

#[tokio::test]
async fn o_app_desktop_usa_cors_e_ainda_precisa_do_token() {
    let api = serve().await;
    let preflight = api
        .http
        .request(Method::OPTIONS, api.url("/snapshot"))
        .header("origin", "tauri://localhost")
        .header("access-control-request-method", "GET")
        .send()
        .await
        .unwrap();
    assert_eq!(preflight.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        preflight.headers()["access-control-allow-origin"],
        "tauri://localhost"
    );

    let get = |token: &str| {
        api.http
            .get(api.url("/snapshot"))
            .header("origin", "tauri://localhost")
            .bearer_auth(token)
            .send()
    };
    let ok = get(TOKEN).await.unwrap();
    assert_eq!(ok.status(), StatusCode::OK);
    assert_eq!(
        ok.headers()["access-control-allow-origin"],
        "tauri://localhost"
    );
    assert_eq!(
        get("errado").await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );

    // outras origens não ganham nem o preflight
    let other = api
        .http
        .request(Method::OPTIONS, api.url("/snapshot"))
        .header("origin", "http://localhost:3000")
        .send()
        .await
        .unwrap();
    assert_eq!(other.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn secoes_agrupam_workspaces_e_excluir_nao_leva_nada_junto() {
    let api = serve().await;
    let repo = api.register_repo().await;
    let mut ws = api.ws("").await;
    let (st, created) = api.post("/workspaces", json!({"repositoryId": repo})).await;
    assert_eq!(st, StatusCode::ACCEPTED, "{created}");
    let path = format!("/workspaces/{}", created["id"].as_str().unwrap());

    let (st, section) = api.post("/sections", json!({"name": "  Billing "})).await;
    assert_eq!(st, StatusCode::CREATED, "{section}");
    assert_eq!(section["name"], "Billing");
    until(&mut ws, |m| m["type"] == "sections.changed").await;
    let (st, _) = api.post("/sections", json!({"name": "billing"})).await;
    assert_eq!(st, StatusCode::CONFLICT);
    let (st, _) = api.post("/sections", json!({"name": " "})).await;
    assert!(st.is_client_error());

    let (st, moved) = api.patch(&path, json!({"sectionId": section["id"]})).await;
    assert_eq!(st, StatusCode::OK, "{moved}");
    assert_eq!(moved["sectionId"], section["id"]);
    // mudar só o status não tira da seção
    let (_, moved) = api.patch(&path, json!({"status": "review"})).await;
    assert_eq!(moved["sectionId"], section["id"]);
    let (st, _) = api.patch(&path, json!({"sectionId": "nao-existe"})).await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    let one = format!("/sections/{}", section["id"].as_str().unwrap());
    let (st, _) = api.patch(&one, json!({"name": "Payments"})).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (_, snapshot) = api.get("/snapshot").await;
    assert_eq!(snapshot["sections"][0]["name"], "Payments");

    let (st, _) = api.call(Method::DELETE, &one, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (_, snapshot) = api.get("/snapshot").await;
    assert_eq!(snapshot["sections"], json!([]));
    assert_eq!(snapshot["workspaces"][0]["sectionId"], Value::Null);
    assert_eq!(snapshot["workspaces"][0]["status"], "review");
}

#[tokio::test]
async fn busca_nas_conversas_pela_api() {
    use aidle_store::SessionState;

    let api = serve().await;
    let ws = common::ready_workspace(&api.env, "oslo").await;
    let s = common::new_session(&api.env, &ws).await;
    let mut rx = api.env.core.bus.subscribe();
    api.env
        .core
        .send_message(&s.id, "Qual é a configuração do pêssego?")
        .await
        .unwrap();
    common::until_state(&mut rx, &s.id, SessionState::Idle).await;

    let (st, hits) = api.get("/search?q=configuracao%20pessego").await;
    assert_eq!(st, StatusCode::OK, "{hits}");
    // a pergunta e a resposta do agente (que a repete) casam
    let hits = hits.as_array().unwrap();
    assert_eq!(hits.len(), 2);
    let hit = hits
        .iter()
        .find(|h| h["fromUser"] == true)
        .expect("a pergunta");
    assert_eq!(hit["sessionId"], s.id);
    assert_eq!(hit["workspaceId"], ws.id);
    assert_eq!(hit["archived"], false);
    assert!(
        hit["snippet"]
            .as_str()
            .unwrap()
            .contains("\u{1}configuração\u{2}")
    );

    // sem texto, sem resultado; sem token, recusado
    assert_eq!(api.get("/search").await.1, json!([]));
    assert_eq!(api.get("/search?q=zzzz").await.1, json!([]));
    let res = api.http.get(api.url("/search?q=oi")).send().await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

impl Api {
    /// Uma mensagem JSON-RPC para `/mcp`.
    async fn rpc(&self, method: &str, params: Value) -> Value {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        self.post("/mcp", body).await.1
    }

    /// Chama uma ferramenta MCP: `(isError, resultado)`, com o texto lido como JSON se der.
    async fn tool(&self, name: &str, args: Value) -> (bool, Value) {
        let reply = self
            .rpc("tools/call", json!({"name": name, "arguments": args}))
            .await;
        let result = &reply["result"];
        assert!(result.is_object(), "{reply}");
        let text = result["content"][0]["text"].as_str().unwrap();
        let value = serde_json::from_str(text).unwrap_or(Value::String(text.into()));
        (result["isError"].as_bool().unwrap(), value)
    }
}

#[tokio::test]
async fn mcp_fala_o_protocolo_e_exige_o_token() {
    let api = serve().await;

    let init = api
        .rpc(
            "initialize",
            json!({"protocolVersion": "2025-03-26", "capabilities": {}}),
        )
        .await;
    assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(init["result"]["serverInfo"]["name"], "aidle");
    // versão desconhecida: responde com a que sabe
    let init = api
        .rpc("initialize", json!({"protocolVersion": "1999-01-01"}))
        .await;
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");

    assert_eq!(api.rpc("ping", json!({})).await["result"], json!({}));
    let listed = api.rpc("tools/list", json!({})).await;
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "list_repositories",
            "list_workspaces",
            "start_task",
            "send_message",
            "get_session",
            "read_messages",
            "wait_for_sessions",
            "stop_session",
            "archive_workspace",
            "list_characters",
            "get_character",
            "save_character",
            "preview_character",
            "set_active_character"
        ]
    );

    assert_eq!(api.rpc("nope", json!({})).await["error"]["code"], -32601);
    let bad = api
        .rpc("tools/call", json!({"name": "nope", "arguments": {}}))
        .await;
    assert_eq!(bad["error"]["code"], -32602);
    let missing = api
        .rpc(
            "tools/call",
            json!({"name": "get_session", "arguments": {}}),
        )
        .await;
    assert_eq!(missing["error"]["code"], -32602);

    // notificação: sem resposta
    let (st, _) = api
        .post(
            "/mcp",
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        )
        .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    // lote e lixo são recusados; GET não existe (sem fluxo do servidor para o cliente)
    let (st, v) = api
        .post(
            "/mcp",
            json!([{"jsonrpc": "2.0", "id": 1, "method": "ping"}]),
        )
        .await;
    assert_eq!(
        (st, &v["error"]["code"]),
        (StatusCode::BAD_REQUEST, &json!(-32600))
    );
    let res = api
        .http
        .post(api.url("/mcp"))
        .bearer_auth(TOKEN)
        .header("content-type", "application/json")
        .body("{nope")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(api.get("/mcp").await.0, StatusCode::METHOD_NOT_ALLOWED);

    // como o resto da API: sem token, nada
    let res = api
        .http
        .post(api.url("/mcp"))
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn mcp_delega_uma_tarefa_espera_e_le_o_resultado() {
    let api = serve().await;
    let repo_id = api.register_repo().await;

    let (err, repos) = api.tool("list_repositories", json!({})).await;
    assert!(!err);
    assert_eq!(repos[0]["id"], repo_id);

    // o maestro não escala para o modo automático
    let (err, why) = api
        .tool(
            "start_task",
            json!({"repositoryId": repo_id, "prompt": "x", "permissionMode": "auto"}),
        )
        .await;
    assert!(
        err && why.as_str().unwrap().contains("not available"),
        "{why}"
    );
    // repositório que não existe: erro da ferramenta, não do protocolo
    let (err, _) = api
        .tool(
            "start_task",
            json!({"repositoryId": "nao-existe", "prompt": "x"}),
        )
        .await;
    assert!(err);

    // delega: cria workspace e sessão e manda o prompt
    let (err, task) = api
        .tool(
            "start_task",
            json!({"repositoryId": repo_id, "prompt": "oi do maestro", "name": "maestro-um"}),
        )
        .await;
    assert!(!err, "{task}");
    let (sid, wid) = (
        task["sessionId"].as_str().unwrap().to_string(),
        task["workspaceId"].as_str().unwrap().to_string(),
    );
    assert_eq!(task["name"], "maestro-um");

    let (err, done) = api
        .tool(
            "wait_for_sessions",
            json!({"sessionIds": [sid], "timeoutSeconds": 30}),
        )
        .await;
    assert!(!err, "{done}");
    assert_eq!(done["timedOut"], false);
    let session = &done["sessions"][0];
    assert_eq!(session["state"], "idle");
    assert_eq!(session["working"], false);
    assert_eq!(session["needsUser"], false);
    assert!(
        session["lastAssistantMessage"]["text"]
            .as_str()
            .unwrap()
            .contains("oi do maestro")
    );

    let (_, listed) = api.tool("list_workspaces", json!({})).await;
    let ws = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == wid)
        .unwrap();
    assert_eq!(ws["state"], "ready");
    assert_eq!(ws["sessions"][0]["id"], sid);

    let (_, page) = api.tool("read_messages", json!({"sessionId": sid})).await;
    let roles: Vec<&str> = page["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["role"].as_str().unwrap())
        .collect();
    assert_eq!(roles, ["user", "assistant"]);
    assert_eq!(page["messages"][0]["text"], "oi do maestro");
    // paginar pelo id devolvido não repete nada
    let after = page["nextAfterEventId"].clone();
    let (_, rest) = api
        .tool(
            "read_messages",
            json!({"sessionId": sid, "afterEventId": after}),
        )
        .await;
    assert!(rest["messages"].as_array().unwrap().is_empty());
    let (_, one) = api
        .tool("read_messages", json!({"sessionId": sid, "limit": 1}))
        .await;
    assert_eq!(one["messages"].as_array().unwrap().len(), 1);

    // acompanhamento na mesma sessão
    let (err, _) = api
        .tool(
            "send_message",
            json!({"sessionId": sid, "text": "mais uma"}),
        )
        .await;
    assert!(!err);
    api.tool(
        "wait_for_sessions",
        json!({"sessionIds": [sid], "timeoutSeconds": 30}),
    )
    .await;

    // um comando que pede permissão para você: o maestro vê que parou e por quê, e não espera
    let (_, again) = api
        .tool(
            "send_message",
            json!({"sessionId": sid, "text": "tool touch a"}),
        )
        .await;
    assert_eq!(again["state"], "working");
    let (_, stopped) = api
        .tool(
            "wait_for_sessions",
            json!({"sessionIds": [sid], "timeoutSeconds": 30}),
        )
        .await;
    assert_eq!(stopped["timedOut"], false);
    let s = &stopped["sessions"][0];
    assert_eq!(
        (s["state"].as_str(), s["needsUser"].clone()),
        (Some("waiting_for_user"), json!(true))
    );
    assert_eq!(s["pendingRequests"][0]["tool"], "Bash");
    // e enquanto espera, não aceita outra mensagem
    let (err, _) = api
        .tool("send_message", json!({"sessionId": sid, "text": "outra"}))
        .await;
    assert!(err);

    // sessão que não existe
    let (err, _) = api.tool("get_session", json!({"sessionId": "nada"})).await;
    assert!(err);
}

#[tokio::test]
async fn mcp_nao_deixa_o_maestro_passar_do_teto_de_agentes() {
    let api = serve().await;
    let repo_id = api.register_repo().await;
    // oito agentes parados esperando você
    for i in 0..8 {
        let (err, task) = api
            .tool(
                "start_task",
                json!({"repositoryId": repo_id, "prompt": "tool touch a", "name": format!("agente-{i}")}),
            )
            .await;
        assert!(!err, "{i}: {task}");
    }
    // o nono não nasce, e nenhum workspace sobra pela metade
    let (err, why) = api
        .tool(
            "start_task",
            json!({"repositoryId": repo_id, "prompt": "mais um"}),
        )
        .await;
    assert!(err && why.as_str().unwrap().contains("limit is 8"), "{why}");
    let (_, listed) = api.tool("list_workspaces", json!({})).await;
    assert_eq!(listed.as_array().unwrap().len(), 8);
}

// ── personagens ─────────────────────────────────────────────────────────────────────────

fn character(id: &str, name: &str) -> Value {
    json!({
        "format": "aidle.character/1",
        "id": id,
        "name": name,
        "size": [16, 16],
        "palette": {"a": "#112233"},
        "states": {"idle": {"fps": 2, "frames": [vec!["a".repeat(16); 16]]}},
    })
}

async fn listed(api: &Api) -> Vec<(String, bool, bool)> {
    let (st, list) = api.get("/characters").await;
    assert_eq!(st, StatusCode::OK, "{list}");
    list.as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["id"].as_str().unwrap().to_string(),
                c["builtin"].as_bool().unwrap(),
                c["active"].as_bool().unwrap(),
            )
        })
        .collect()
}

#[tokio::test]
async fn personagens_criar_ativar_e_excluir() {
    let api = serve().await;
    let mine = |id: &str, builtin, active| (id.to_string(), builtin, active);
    assert_eq!(
        listed(&api).await,
        [mine("goatee", true, true), mine("curly", true, false)]
    );
    let (st, doc) = api.get("/characters/active").await;
    assert_eq!((st, &doc["id"]), (StatusCode::OK, &json!("goatee")));

    let mut ws = api.ws("").await;
    assert_eq!(recv(&mut ws).await["type"], "hello");

    let put = |id: &'static str, doc: Value| api.call(Method::PUT, id, Some(doc));
    let (st, body) = put("/characters/robo", character("robo", "Robo")).await;
    assert_eq!(st, StatusCode::CREATED, "{body}");
    assert_eq!(recv(&mut ws).await["type"], "characters.changed");
    let (st, _) = put("/characters/robo", character("robo", "Robo 2")).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (_, doc) = api.get("/characters/robo").await;
    assert_eq!(doc, character("robo", "Robo 2"));
    assert_eq!(recv(&mut ws).await["type"], "characters.changed");

    let (st, _) = put("/characters/active", json!({"id": "robo"})).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    assert_eq!(recv(&mut ws).await["type"], "characters.changed");
    assert_eq!(api.get("/characters/active").await.1["id"], "robo");
    assert_eq!(listed(&api).await[2], mine("robo", false, true));
    let (st, _) = put("/characters/active", json!({"id": "nada"})).await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    let (st, _) = api.call(Method::DELETE, "/characters/robo", None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    assert_eq!(recv(&mut ws).await["type"], "characters.changed");
    assert_eq!(api.get("/characters/active").await.1["id"], "goatee");
    assert_eq!(api.get("/characters/robo").await.0, StatusCode::NOT_FOUND);
    let (st, _) = api.call(Method::DELETE, "/characters/robo", None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    // o mesmo id de novo não volta ativo
    put("/characters/robo", character("robo", "Robo")).await;
    assert_eq!(api.get("/characters/active").await.1["id"], "goatee");
}

#[tokio::test]
async fn personagem_ativo_apagado_por_fora_volta_ao_padrao() {
    let api = serve().await;
    let doc = character("robo", "Robo");
    api.call(Method::PUT, "/characters/robo", Some(doc)).await;
    api.call(
        Method::PUT,
        "/characters/active",
        Some(json!({"id": "robo"})),
    )
    .await;
    let dir = api.env.core.config.data_dir.join("characters");
    std::fs::write(dir.join("robo.json"), "{").unwrap();
    // um arquivo quebrado some da lista e não fica ativo
    assert_eq!(listed(&api).await.len(), 2);
    assert_eq!(api.get("/characters/active").await.1["id"], "goatee");
    std::fs::remove_file(dir.join("robo.json")).unwrap();
    assert_eq!(api.get("/characters/active").await.1["id"], "goatee");
}

#[tokio::test]
async fn personagens_recusam_o_que_nao_pode() {
    let api = serve().await;
    let put = |path: &'static str, doc: Value| api.call(Method::PUT, path, Some(doc));

    let mut bad = character("robo", "Robo");
    bad["states"]["idle"]["frames"][0][1] = json!("b".repeat(16));
    let (st, body) = put("/characters/robo", bad).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("state \"idle\", frame 1, row 2, column 1"),
        "{body}"
    );
    let (st, _) = put("/characters/outro", character("robo", "Robo")).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // embutidos são só leitura
    let (st, _) = put("/characters/goatee", character("goatee", "Outro")).await;
    assert_eq!(st, StatusCode::CONFLICT);
    let (st, _) = api.call(Method::DELETE, "/characters/curly", None).await;
    assert_eq!(st, StatusCode::CONFLICT);
    assert_eq!(api.get("/characters/goatee").await.1["name"], "Goatee");

    // nada sai da pasta dos personagens
    let data = api.env.core.config.data_dir.clone();
    std::fs::create_dir_all(data.join("characters")).unwrap();
    std::fs::write(data.join("fora.json"), "intacto").unwrap();
    let (st, _) = put("/characters/..%2Ffora", character("../fora", "X")).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    for method in [Method::GET, Method::DELETE] {
        let (st, _) = api.call(method, "/characters/..%2Ffora", None).await;
        assert_eq!(st, StatusCode::NOT_FOUND);
    }
    let (st, _) = put("/characters/active", json!({"id": "../fora"})).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    assert_eq!(
        std::fs::read_to_string(data.join("fora.json")).unwrap(),
        "intacto"
    );

    let res = api.http.get(api.url("/characters")).send().await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn requirements_report_the_agent_and_git() {
    let api = serve().await;
    let (status, body) = api.call(Method::GET, "/requirements", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["ready"], json!(true), "{body}");
    assert_eq!(body["claudeInstalled"], json!(true));
    assert_eq!(body["claudeLoggedIn"], json!(true));
    assert_eq!(body["gitInstalled"], json!(true));
    assert_eq!(body["ghInstalled"], json!(true));
}
