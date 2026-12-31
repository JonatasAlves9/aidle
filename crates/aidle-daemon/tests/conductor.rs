// SPDX-License-Identifier: AGPL-3.0-or-later

//! O conductor de ponta a ponta: API e MCP numa porta livre, com o agente falso.

mod common;

use std::sync::Arc;

use aidle_agent::ClaudeAdapter;
use aidle_daemon::{Config, Core, NewSessionRequest};
use aidle_store::{PermissionMode, SessionPatch, SessionState, Store, WorkspaceKind};
use common::*;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

const TOKEN: &str = "token-de-teste-0123456789abcdef0123456789";

struct Api {
    env: Env,
    base: String,
    http: reqwest::Client,
}

async fn listen(core: &Core) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    core.set_listen_addr(addr);
    let router = aidle_daemon::router(core.clone(), TOKEN);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{addr}")
}

async fn serve() -> Api {
    let env = env();
    let base = listen(&env.core).await;
    Api {
        env,
        base,
        http: reqwest::Client::new(),
    }
}

impl Api {
    async fn call(
        &self,
        token: &str,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut req = self
            .http
            .request(method, format!("{}{path}", self.base))
            .bearer_auth(token);
        if let Some(b) = body {
            req = req.json(&b);
        }
        let res = req.send().await.unwrap();
        let status = res.status();
        let text = res.text().await.unwrap();
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    /// Chama uma ferramenta MCP com o token dado: `(isError, resultado)`.
    async fn tool(&self, token: &str, name: &str, args: Value) -> (bool, Value) {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": name, "arguments": args}});
        let (status, reply) = self.call(token, Method::POST, "/mcp", Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{reply}");
        let result = &reply["result"];
        let text = result["content"][0]["text"].as_str().unwrap();
        let value = serde_json::from_str(text).unwrap_or(Value::String(text.into()));
        (result["isError"].as_bool().unwrap(), value)
    }

    /// Manda uma mensagem ao agente falso e devolve o que ele respondeu.
    async fn ask(&self, session_id: &str, message: &str) -> String {
        let mut rx = self.env.core.bus.subscribe();
        self.env
            .core
            .send_message(session_id, message)
            .await
            .unwrap();
        until_state(&mut rx, session_id, SessionState::Idle).await;
        let reply = self.env.core.last_assistant_message(session_id).await;
        reply.unwrap().unwrap().payload["text"]
            .as_str()
            .unwrap()
            .to_string()
    }

    /// Um conductor com o token restrito dele, lido do ambiente do agente.
    async fn conductor(&self) -> (String, String, String) {
        let c = self.env.core.get_or_create_conductor().await.unwrap();
        let token = self.ask(&c.session.id, "env AIDLE_MCP_TOKEN").await;
        (c.workspace.id, c.session.id, token)
    }
}

#[tokio::test]
async fn get_or_create_devolve_sempre_o_mesmo() {
    let api = serve().await;
    let (first, second) = tokio::join!(
        api.call(TOKEN, Method::POST, "/conductor", None),
        api.call(TOKEN, Method::POST, "/conductor", None),
    );
    assert_eq!(first.0, StatusCode::OK, "{}", first.1);
    assert_eq!(first.1["workspace"]["id"], second.1["workspace"]["id"]);
    assert_eq!(first.1["session"]["id"], second.1["session"]["id"]);
    assert_eq!(first.1["workspace"]["kind"], "conductor");
    assert!(first.1["name"].as_str().is_some_and(|n| !n.is_empty()));
    assert_eq!(first.1["workspace"]["state"], "ready");

    let core = &api.env.core;
    let wid = first.1["workspace"]["id"].as_str().unwrap();
    let sid = first.1["session"]["id"].as_str().unwrap();
    // conversa única, sem arquivar e sem trocar o modo de permissão
    let another = core
        .create_session(NewSessionRequest {
            workspace_id: wid.into(),
            ..Default::default()
        })
        .await;
    assert!(another.is_err());
    assert!(core.archive_workspace(wid, true).await.is_err());
    let patch = SessionPatch {
        permission_mode: Some(PermissionMode::Auto),
        ..Default::default()
    };
    assert!(core.update_session(sid, patch).await.is_err());

    // o repositório dele é interno: não aparece nem aceita trabalho
    assert!(core.list_repositories().await.unwrap().is_empty());
    let ws = core.get_workspace(wid).await.unwrap();
    let (err, why) = api
        .tool(
            TOKEN,
            "start_task",
            json!({"repositoryId": ws.repository_id, "prompt": "x"}),
        )
        .await;
    assert!(err && why.as_str().unwrap().contains("reserved"), "{why}");

    // excluída a conversa, o workspace fica e nasce outra
    core.delete_session(sid).await.unwrap();
    let next = core.get_or_create_conductor().await.unwrap();
    assert_eq!(next.workspace.id, wid);
    assert_ne!(next.session.id, sid);
}

#[tokio::test]
async fn sobrevive_ao_reinicio() {
    let e = env();
    let daemon = || {
        let dir = e._dir.path();
        let config = Config::new(dir.join("data"), dir.join("workspaces"));
        std::fs::create_dir_all(&config.data_dir).unwrap();
        let store = Store::open(config.db_path()).unwrap();
        let agent = ClaudeAdapter::with_program(aidle_agent::testing::fake_claude_path());
        Core::new(config, store, Arc::new(agent))
    };
    let first = daemon().get_or_create_conductor().await.unwrap();
    let again = daemon().get_or_create_conductor().await.unwrap();
    assert_eq!(first.workspace.id, again.workspace.id);
    assert_eq!(first.session.id, again.session.id);
    assert_eq!(again.workspace.kind, WorkspaceKind::Conductor);
}

#[tokio::test]
async fn o_agente_recebe_o_mcp_os_limites_e_um_token_restrito() {
    let api = serve().await;
    let (_, sid, token) = api.conductor().await;
    let args = api.ask(&sid, "args").await;

    assert!(args.contains("--mcp-config"), "{args}");
    assert!(args.contains(&format!("{}/mcp", api.base)), "{args}");
    assert!(args.contains("--strict-mcp-config"), "{args}");
    assert!(args.contains("Bearer ${AIDLE_MCP_TOKEN}"), "{args}");
    let denied = args
        .split("--disallowedTools ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .unwrap();
    for tool in ["Bash", "Edit", "Write", "NotebookEdit", "Task"] {
        assert!(denied.split(',').any(|t| t == tool), "{tool}: {denied}");
    }
    assert!(args.contains("mcp__aidle__*"), "{args}");
    assert!(args.contains("You are Maestro"), "{args}");
    // nenhum segredo na linha de comando
    let secret = token.split_once('.').unwrap().1;
    assert!(!args.contains(secret) && !args.contains(TOKEN), "{args}");
    assert_ne!(token, TOKEN);

    // o token restrito abre o `POST /mcp` e nada mais
    let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
    let (status, _) = api
        .call(&token, Method::POST, "/mcp", Some(ping.clone()))
        .await;
    assert_eq!(status, StatusCode::OK);
    for (method, path) in [
        (Method::GET, "/snapshot"),
        (Method::GET, "/repositories"),
        (Method::POST, "/conductor"),
        (Method::GET, "/mcp"),
    ] {
        let (status, _) = api.call(&token, method.clone(), path, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
    }
    let res = api
        .http
        .get(format!("{}/ws?token={token}", api.base))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    // um segredo inventado não entra, nem um caminho no lugar do id
    for bad in [format!("{sid}.00"), format!("../token.{secret}")] {
        let (status, _) = api
            .call(&bad, Method::POST, "/mcp", Some(ping.clone()))
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{bad}");
    }
    // e deixa de valer com a conversa
    api.env.core.delete_session(&sid).await.unwrap();
    let (status, _) = api.call(&token, Method::POST, "/mcp", Some(ping)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // as outras sessões continuam sem MCP injetado nem variável
    let ws = ready_workspace(&api.env, "comum").await;
    let s = new_session(&api.env, &ws).await;
    let args = api.ask(&s.id, "args").await;
    assert!(!args.contains("--mcp-config") && !args.contains("--disallowedTools"));
    assert_eq!(api.ask(&s.id, "env AIDLE_MCP_TOKEN").await, "(unset)");
}

#[tokio::test]
async fn delega_marca_a_origem_para_e_arquiva() {
    let api = serve().await;
    let core = &api.env.core;
    let (conductor_ws, conductor_session, scoped) = api.conductor().await;

    // sem repositório: vai para o repositório vazio das tarefas
    let (err, task) = api
        .tool(
            &scoped,
            "start_task",
            json!({"prompt": "tool touch a", "name": "avulsa"}),
        )
        .await;
    assert!(!err, "{task}");
    let wid = task["workspaceId"].as_str().unwrap();
    let sid = task["sessionId"].as_str().unwrap();
    let ws = core.get_workspace(wid).await.unwrap();
    assert_eq!(ws.kind, WorkspaceKind::Work);
    assert_eq!(
        ws.parent_session_id.as_deref(),
        Some(conductor_session.as_str())
    );
    let repo = core.get_repository(&ws.repository_id).await.unwrap();
    assert_eq!(repo.name, "Scratch");

    // com o token completo, sem origem
    let (err, other) = api
        .tool(
            TOKEN,
            "start_task",
            json!({"prompt": "oi", "name": "externa"}),
        )
        .await;
    assert!(!err, "{other}");
    let ws = core
        .get_workspace(other["workspaceId"].as_str().unwrap())
        .await
        .unwrap();
    assert_eq!(ws.parent_session_id, None);

    // o conductor não aparece na lista, e não dá para pará-lo nem arquivá-lo
    let (_, listed) = api.tool(&scoped, "list_workspaces", json!({})).await;
    let listed = listed.as_array().unwrap();
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().all(|w| w["id"] != conductor_ws.as_str()));
    let (err, _) = api
        .tool(
            &scoped,
            "stop_session",
            json!({"sessionId": conductor_session}),
        )
        .await;
    assert!(err);
    let (err, _) = api
        .tool(
            &scoped,
            "archive_workspace",
            json!({"workspaceId": conductor_ws}),
        )
        .await;
    assert!(err);

    // ocupada (esperando permissão): arquivar recusa, parar resolve
    api.tool(
        &scoped,
        "wait_for_sessions",
        json!({"sessionIds": [sid], "timeoutSeconds": 30}),
    )
    .await;
    let (err, why) = api
        .tool(&scoped, "archive_workspace", json!({"workspaceId": wid}))
        .await;
    assert!(
        err && why.as_str().unwrap().contains("stop_session"),
        "{why}"
    );
    let (err, stopped) = api
        .tool(&scoped, "stop_session", json!({"sessionId": sid}))
        .await;
    assert!(!err, "{stopped}");
    assert_eq!(stopped["state"], "idle");
    assert!(!core.is_working(sid));
    let (err, done) = api
        .tool(&scoped, "archive_workspace", json!({"workspaceId": wid}))
        .await;
    assert!(!err, "{done}");
    assert_eq!(done["state"], "archived");

    // o conductor não manda mensagem a uma sessão automática
    let auto = other["sessionId"].as_str().unwrap();
    api.tool(
        &scoped,
        "wait_for_sessions",
        json!({"sessionIds": [auto], "timeoutSeconds": 30}),
    )
    .await;
    let patch = SessionPatch {
        permission_mode: Some(PermissionMode::Auto),
        ..Default::default()
    };
    core.update_session(auto, patch).await.unwrap();
    let (err, why) = api
        .tool(
            &scoped,
            "send_message",
            json!({"sessionId": auto, "text": "x"}),
        )
        .await;
    assert!(err && why.as_str().unwrap().contains("automatic"), "{why}");

    // a conversa do conductor fica fora da busca
    api.ask(&conductor_session, "echo abacaxi").await;
    assert!(
        core.search_messages("abacaxi", 10)
            .await
            .unwrap()
            .is_empty()
    );
}
