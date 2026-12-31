// SPDX-License-Identifier: AGPL-3.0-or-later

//! O conductor de ponta a ponta: API e MCP numa porta livre, com o agente falso.

mod common;

use std::sync::Arc;
use std::time::Duration;

use aidle_agent::ClaudeAdapter;
use aidle_daemon::{Config, Core, NewSessionRequest, PermissionDecision};
use aidle_store::{
    EventType, PermissionMode, SessionEvent, SessionPatch, SessionState, Store, WorkspaceKind,
};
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
    // os avisos de tarefas não podem ocupar o conductor no meio dos outros testes
    serve_with(|c| c.task_update_delay = Duration::from_secs(600)).await
}

async fn serve_with(adjust: impl FnOnce(&mut Config)) -> Api {
    let env = env_with(adjust);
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

    // fora de um turno não há a quem perguntar: nada vai para a sessão automática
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
    let args = json!({"sessionId": auto, "text": "x"});
    let (err, why) = api.tool(&scoped, "send_message", args).await;
    assert!(err && why.as_str().unwrap().contains("not sent"), "{why}");

    // a conversa do conductor fica fora da busca
    api.ask(&conductor_session, "echo abacaxi").await;
    assert!(
        core.search_messages("abacaxi", 10)
            .await
            .unwrap()
            .is_empty()
    );
}

// ── avisos de tarefas ───────────────────────────────────────────────────────────────────

/// Um conductor com avisos rápidos: `(api, sessão, token)`.
async fn watching(delay_ms: u64, window_s: u64) -> (Api, String, String) {
    let api = serve_with(|c| {
        c.task_update_delay = Duration::from_millis(delay_ms);
        c.task_update_window = Duration::from_secs(window_s);
    })
    .await;
    let (_, session, token) = api.conductor().await;
    (api, session, token)
}

async fn eventually<T>(what: &str, mut check: impl AsyncFnMut() -> Option<T>) -> T {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            if let Some(v) = check().await {
                return v;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timeout esperando {what}"))
}

impl Api {
    /// Abre uma tarefa pelo MCP: `(workspace, sessão)`.
    async fn start(&self, token: &str, name: &str, prompt: &str) -> (String, String) {
        let args = json!({"name": name, "prompt": prompt});
        let (err, task) = self.tool(token, "start_task", args).await;
        assert!(!err, "{task}");
        let field = |k: &str| task[k].as_str().unwrap().to_string();
        (field("workspaceId"), field("sessionId"))
    }

    /// Os avisos de tarefas que já chegaram à conversa.
    async fn updates(&self, conductor: &str) -> Vec<SessionEvent> {
        let events = self.env.core.list_session_events(conductor, 0, 1000).await;
        events
            .unwrap()
            .into_iter()
            .filter(|e| e.event_type == EventType::UserMessage)
            .filter(|e| e.payload["source"] == "task_update")
            .collect()
    }

    /// Espera o `n`-ésimo aviso e a resposta do conductor a ele.
    async fn update(&self, conductor: &str, n: usize) -> SessionEvent {
        let event = eventually("o aviso", async || {
            self.updates(conductor).await.get(n - 1).cloned()
        })
        .await;
        self.idle(conductor).await;
        event
    }

    async fn idle(&self, session: &str) {
        eventually("a sessão ficar ociosa", async || {
            (!self.env.core.is_working(session)).then_some(())
        })
        .await;
    }

    async fn state(&self, session: &str, state: SessionState) {
        eventually("o estado da sessão", async || {
            (self.env.core.get_session(session).await.unwrap().state == state).then_some(())
        })
        .await;
    }

    /// Deixa o conductor no meio de um turno, esperando uma resposta.
    async fn hold(&self, conductor: &str) {
        self.env.core.send_message(conductor, "ask").await.unwrap();
        self.state(conductor, SessionState::WaitingForUser).await;
    }

    async fn answer(&self, session: &str) {
        let pending = self.env.core.pending_permissions(session).await.unwrap();
        let request = pending[0].payload["requestId"].as_str().unwrap();
        let deny = PermissionDecision::Deny { message: None };
        self.env
            .core
            .respond_permission(session, request, deny)
            .await
            .unwrap();
    }
}

/// Os `sessionId` de um aviso, ordenados.
fn sessions_of(update: &SessionEvent) -> Vec<String> {
    let tasks = update.payload["tasks"].as_array().unwrap();
    let mut ids: Vec<String> = tasks
        .iter()
        .map(|t| t["sessionId"].as_str().unwrap().to_string())
        .collect();
    ids.sort();
    ids
}

#[tokio::test]
async fn avisa_quando_a_tarefa_termina() {
    let (api, conductor, token) = watching(200, 60).await;
    let (wid, sid) = api.start(&token, "um", "echo resultado pronto").await;
    let update = api.update(&conductor, 1).await;

    // o contrato com a UI: nem um campo a mais
    let payload = update.payload.as_object().unwrap();
    let mut keys: Vec<&str> = payload.keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, ["source", "tasks", "text"]);
    assert_eq!(
        update.payload["tasks"],
        json!([{"workspaceId": wid, "sessionId": sid, "state": "finished"}])
    );
    let text = update.payload["text"].as_str().unwrap();
    assert!(text.starts_with("[task update]\n"), "{text}");
    for part in ["um", &wid, &sid, "finished", "echo: resultado pronto"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    // o agente recebeu o texto, e o aviso não gera outro
    let reply = api.env.core.last_assistant_message(&conductor).await;
    let reply = reply.unwrap().unwrap();
    assert!(
        reply.payload["text"]
            .as_str()
            .unwrap()
            .contains("[task update]")
    );
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(api.updates(&conductor).await.len(), 1);
}

#[tokio::test]
async fn junta_os_que_terminam_perto() {
    let (api, conductor, token) = watching(1500, 60).await;
    let mut ids = vec![];
    for name in ["a", "b", "c"] {
        ids.push(api.start(&token, name, "oi").await.1);
    }
    let mut seen = eventually("os três primeiros avisos", async || {
        let all: Vec<String> = api
            .updates(&conductor)
            .await
            .iter()
            .flat_map(sessions_of)
            .collect();
        (all.len() == 3).then_some(api.updates(&conductor).await.len())
    })
    .await;
    api.idle(&conductor).await;
    // agora os três terminam praticamente juntos
    for id in &ids {
        api.env.core.send_message(id, "later").await.unwrap();
    }
    seen += 1;
    let update = api.update(&conductor, seen).await;
    ids.sort();
    assert_eq!(sessions_of(&update), ids);
}

#[tokio::test]
async fn espera_o_conductor_desocupar() {
    let (api, conductor, token) = watching(100, 60).await;
    api.hold(&conductor).await;
    let (_, a) = api.start(&token, "a", "oi").await;
    let (_, b) = api.start(&token, "b", "crash").await;
    api.state(&a, SessionState::Idle).await;
    api.state(&b, SessionState::Failed).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(api.updates(&conductor).await.is_empty());

    api.answer(&conductor).await;
    let update = api.update(&conductor, 1).await;
    let mut states: Vec<(String, String)> = update.payload["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            let field = |k: &str| t[k].as_str().unwrap().to_string();
            (field("sessionId"), field("state"))
        })
        .collect();
    states.sort();
    let mut expected = vec![(a, "finished".into()), (b, "failed".into())];
    expected.sort();
    assert_eq!(states, expected);
    let text = update.payload["text"].as_str().unwrap();
    assert!(text.contains("boom"), "{text}");
}

#[tokio::test]
async fn diz_o_que_esta_pendente_e_descarta_o_que_envelheceu() {
    let (api, conductor, token) = watching(100, 60).await;
    let (_, sid) = api.start(&token, "um", "tool touch a").await;
    let update = api.update(&conductor, 1).await;
    assert_eq!(update.payload["tasks"][0]["state"], "needs_user");
    let text = update.payload["text"].as_str().unwrap();
    for part in ["Pending: Bash - Run touch a", "Only the user can approve"] {
        assert!(text.contains(part), "{part}: {text}");
    }

    // respondido antes da entrega: o "precisa de você" não chega, só o fim
    api.answer(&sid).await;
    api.update(&conductor, 2).await;
    api.hold(&conductor).await;
    api.env
        .core
        .send_message(&sid, "tool touch b")
        .await
        .unwrap();
    api.state(&sid, SessionState::WaitingForUser).await;
    api.answer(&sid).await;
    api.state(&sid, SessionState::Idle).await;
    api.answer(&conductor).await;
    let update = api.update(&conductor, 3).await;
    assert_eq!(update.payload["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(update.payload["tasks"][0]["state"], "finished");
}

#[tokio::test]
async fn parar_arquivar_e_workspaces_alheios_nao_avisam() {
    let (api, conductor, token) = watching(100, 60).await;
    // com o token completo não há origem
    api.start(TOKEN, "alheia", "oi").await;
    let (wid, slow) = api.start(&token, "lenta", "slow").await;
    let (err, out) = api
        .tool(&token, "stop_session", json!({"sessionId": slow}))
        .await;
    assert!(!err, "{out}");
    let (err, out) = api
        .tool(&token, "archive_workspace", json!({"workspaceId": wid}))
        .await;
    assert!(!err, "{out}");

    // um aviso que estava na fila também sai quando a tarefa é parada
    api.hold(&conductor).await;
    let (_, waiting) = api.start(&token, "parada", "tool touch a").await;
    api.state(&waiting, SessionState::WaitingForUser).await;
    let (err, out) = api
        .tool(&token, "stop_session", json!({"sessionId": waiting}))
        .await;
    assert!(!err, "{out}");
    api.answer(&conductor).await;

    let (_, last) = api.start(&token, "sentinela", "oi").await;
    let update = api.update(&conductor, 1).await;
    assert_eq!(sessions_of(&update), [last]);
}

#[tokio::test]
async fn limita_os_despertares_por_janela() {
    const WINDOW: u64 = 8;
    let (api, conductor, token) = watching(50, WINDOW).await;
    let (_, sid) = api.start(&token, "um", "oi").await;
    let first = api.update(&conductor, 1).await;
    for n in 2..=6 {
        api.env.core.send_message(&sid, "oi").await.unwrap();
        api.update(&conductor, n).await;
    }
    // o sétimo fica para quando a janela abrir, junto com o que chegar até lá
    api.env.core.send_message(&sid, "oi").await.unwrap();
    api.idle(&sid).await;
    let (_, other) = api.start(&token, "dois", "oi").await;
    let seventh = api.update(&conductor, 7).await;
    assert!(seventh.created_at - first.created_at >= (WINDOW * 1000) as i64 - 100);
    let mut both = vec![sid, other];
    both.sort();
    assert_eq!(sessions_of(&seventh), both);
}

#[tokio::test]
async fn compacta_o_conductor_cheio_antes_de_avisar() {
    let (api, conductor, token) = watching(100, 60).await;
    api.ask(&conductor, "full").await;
    api.start(&token, "um", "oi").await;
    api.update(&conductor, 1).await;

    let events = api.env.core.list_session_events(&conductor, 0, 1000).await;
    let sent: Vec<String> = events
        .unwrap()
        .iter()
        .filter(|e| e.event_type == EventType::UserMessage)
        .map(|e| e.payload["text"].as_str().unwrap().to_string())
        .collect();
    let at = sent.iter().position(|t| t == "/compact").unwrap();
    assert!(sent[at + 1].starts_with("[task update]"), "{sent:?}");
    assert_eq!(sent.iter().filter(|t| *t == "/compact").count(), 1);

    // o `/compact` do daemon leva a marca: a UI o mostra como nota, não como algo que você disse
    let events = api.env.core.list_session_events(&conductor, 0, 1000).await;
    let compact = events
        .unwrap()
        .into_iter()
        .find(|e| e.payload["text"] == "/compact")
        .unwrap();
    assert_eq!(compact.payload["source"], "auto_compact");
}

#[tokio::test]
async fn parar_o_conductor_nao_descarta_os_avisos_das_tarefas() {
    // A coalescência é longa de propósito: ao parar, o aviso ainda espera para sair. Com ela
    // curta o aviso saía antes do descarte e o teste passava mesmo com o defeito.
    let (api, conductor, token) = watching(1500, 60).await;
    api.hold(&conductor).await;
    let (_, task) = api.start(&token, "um", "echo pronto").await;
    api.state(&task, SessionState::Idle).await;
    assert!(api.updates(&conductor).await.is_empty());

    api.env.core.cancel_session(&conductor).await.unwrap();
    let update = api.update(&conductor, 1).await;
    assert_eq!(sessions_of(&update), vec![task]);
}

#[tokio::test]
async fn parar_uma_tarefa_continua_descartando_o_aviso_dela() {
    let (api, conductor, token) = watching(100, 60).await;
    api.hold(&conductor).await;
    let (_, stopped) = api.start(&token, "parada", "echo pronto").await;
    let (_, done) = api.start(&token, "pronta", "echo pronto").await;
    api.state(&stopped, SessionState::Idle).await;
    api.state(&done, SessionState::Idle).await;
    // a tarefa volta a trabalhar e é parada: o aviso "terminou" que estava na fila já não vale
    api.env.core.send_message(&stopped, "slow").await.unwrap();
    api.state(&stopped, SessionState::Running).await;
    api.env.core.cancel_session(&stopped).await.unwrap();
    api.answer(&conductor).await;
    let update = api.update(&conductor, 1).await;
    assert_eq!(sessions_of(&update), vec![done]);
}

// ── envio a sessões automáticas ─────────────────────────────────────────────────────────

/// Um conductor no meio de um turno e uma sessão automática: `(api, conductor, token, alvo)`.
async fn asking(adjust: impl FnOnce(&mut Config)) -> (Api, String, String, String) {
    let api = serve_with(|c| {
        c.task_update_delay = Duration::from_secs(600);
        adjust(c);
    })
    .await;
    let (_, conductor, token) = api.conductor().await;
    let ws = ready_workspace(&api.env, "solto").await;
    let target = auto_session(&api.env.core, &ws.id).await;
    api.env.core.send_message(&conductor, "slow").await.unwrap();
    api.state(&conductor, SessionState::Running).await;
    (api, conductor, token, target)
}

async fn auto_session(core: &Core, workspace_id: &str) -> String {
    let request = NewSessionRequest {
        workspace_id: workspace_id.into(),
        permission_mode: Some(PermissionMode::Auto),
        ..Default::default()
    };
    core.create_session(request).await.unwrap().id
}

/// O cartão à espera na conversa do conductor.
async fn card(core: &Core, conductor: &str) -> SessionEvent {
    eventually("o cartão", async || {
        core.pending_permissions(conductor)
            .await
            .unwrap()
            .into_iter()
            .next()
    })
    .await
}

async fn respond(
    core: &Core,
    session: &str,
    card: &SessionEvent,
    decision: PermissionDecision,
) -> aidle_daemon::Result<()> {
    let request = card.payload["requestId"].as_str().unwrap();
    core.respond_permission(session, request, decision).await
}

/// O que a sessão recebeu de mensagens.
async fn received(core: &Core, session: &str) -> Vec<String> {
    let events = core.list_session_events(session, 0, 100).await.unwrap();
    events
        .iter()
        .filter(|e| e.event_type == EventType::UserMessage)
        .map(|e| e.payload["text"].as_str().unwrap().to_string())
        .collect()
}

async fn resolution(core: &Core, session: &str) -> Value {
    let events = core.list_session_events(session, 0, 100).await.unwrap();
    let found = events
        .iter()
        .find(|e| e.event_type == EventType::PermissionResolved);
    found.expect("sem resposta gravada").payload.clone()
}

fn send_to(target: &str, text: &str) -> Value {
    json!({"sessionId": target, "text": text})
}

#[tokio::test]
async fn envia_o_texto_mostrado_so_depois_de_aprovado() {
    let (api, conductor, token, target) = asking(|_| {}).await;
    let core = &api.env.core;
    let message = format!("echo primeira linha\n{}\nfim", "palavra ".repeat(5000));

    let call = api.tool(&token, "send_message", send_to(&target, &message));
    let user = async {
        let card = card(core, &conductor).await;
        assert_eq!(card.payload["toolName"], "SendToAutomaticSession");
        assert_eq!(card.payload["input"]["sessionId"], target.as_str());
        assert_eq!(card.payload["input"]["workspace"], "solto");
        assert_eq!(card.payload["input"]["text"], message.as_str());
        api.state(&conductor, SessionState::WaitingForUser).await;
        assert!(received(core, &target).await.is_empty());
        // não há "sempre": cada envio é um sim
        let always = respond(core, &conductor, &card, PermissionDecision::AllowAlways).await;
        assert!(always.is_err());
        respond(core, &conductor, &card, PermissionDecision::Allow)
            .await
            .unwrap();
    };
    let ((err, done), ()) = tokio::join!(call, user);

    assert!(!err, "{done}");
    assert_eq!(done["approvedByUser"], true);
    assert_eq!(received(core, &target).await, [message]);
    assert_eq!(resolution(core, &conductor).await["decision"], "allow");
    api.state(&conductor, SessionState::Running).await;
    core.cancel_session(&conductor).await.unwrap();
}

#[tokio::test]
async fn negado_nao_envia() {
    let (api, conductor, token, target) = asking(|_| {}).await;
    let core = &api.env.core;
    let call = api.tool(&token, "send_message", send_to(&target, "echo nao"));
    let user = async {
        let card = card(core, &conductor).await;
        let deny = PermissionDecision::Deny { message: None };
        respond(core, &conductor, &card, deny).await.unwrap();
        // já decidido: não dá para aprovar depois
        let late = respond(core, &conductor, &card, PermissionDecision::Allow).await;
        assert!(late.is_err());
    };
    let ((err, why), ()) = tokio::join!(call, user);

    assert!(err && why.as_str().unwrap().contains("denied"), "{why}");
    assert!(received(core, &target).await.is_empty());
    assert_eq!(resolution(core, &conductor).await["decision"], "deny");
    api.state(&conductor, SessionState::Running).await;
    core.cancel_session(&conductor).await.unwrap();
}

#[tokio::test]
async fn parar_o_turno_anula_o_pedido() {
    let (api, conductor, token, target) = asking(|_| {}).await;
    let core = &api.env.core;
    let call = api.tool(&token, "send_message", send_to(&target, "echo nao"));
    let user = async {
        let card = card(core, &conductor).await;
        core.cancel_session(&conductor).await.unwrap();
        let late = respond(core, &conductor, &card, PermissionDecision::Allow).await;
        assert!(late.is_err());
    };
    let ((err, why), ()) = tokio::join!(call, user);

    assert!(err && why.as_str().unwrap().contains("stopped"), "{why}");
    assert!(received(core, &target).await.is_empty());
    assert_eq!(resolution(core, &conductor).await["decision"], "expired");
    api.state(&conductor, SessionState::Idle).await;
}

#[tokio::test]
async fn sem_resposta_o_pedido_expira() {
    let (api, conductor, token, target) =
        asking(|c| c.approval_timeout = Duration::from_millis(300)).await;
    let core = &api.env.core;
    let args = send_to(&target, "echo nao");
    let (err, why) = api.tool(&token, "send_message", args).await;

    assert!(
        err && why.as_str().unwrap().contains("did not answer"),
        "{why}"
    );
    assert!(received(core, &target).await.is_empty());
    assert_eq!(resolution(core, &conductor).await["decision"], "expired");
    assert!(
        core.pending_permissions(&conductor)
            .await
            .unwrap()
            .is_empty()
    );
    core.cancel_session(&conductor).await.unwrap();
}

#[tokio::test]
async fn desistir_da_chamada_retira_o_cartao() {
    let (api, conductor, token, target) = asking(|_| {}).await;
    let core = &api.env.core;
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "send_message", "arguments": send_to(&target, "echo nao")}});
    let request = api
        .http
        .post(format!("{}/mcp", api.base))
        .bearer_auth(&token)
        .json(&body)
        .send();
    // a conexão cai quando o cartão aparece
    tokio::select! {
        _ = request => panic!("a chamada não esperou"),
        _ = card(core, &conductor) => {}
    }
    eventually("o cartão sair", async || {
        let pending = core.pending_permissions(&conductor).await.unwrap();
        pending.is_empty().then_some(())
    })
    .await;
    assert!(received(core, &target).await.is_empty());
    core.cancel_session(&conductor).await.unwrap();
}

#[tokio::test]
async fn confere_o_alvo_e_o_limite_na_hora_do_envio() {
    for busy_target in [true, false] {
        let (api, conductor, token, target) = asking(|_| {}).await;
        let core = &api.env.core;
        let mut others = vec![];
        let call = api.tool(&token, "send_message", send_to(&target, "echo nao"));
        let user = async {
            let card = card(core, &conductor).await;
            if busy_target {
                core.send_message(&target, "slow").await.unwrap();
            } else {
                // o conductor é um dos 8
                let ws = core.get_session(&target).await.unwrap().workspace_id;
                for _ in 0..7 {
                    let other = auto_session(core, &ws).await;
                    core.send_message(&other, "slow").await.unwrap();
                    others.push(other);
                }
            }
            let sent = respond(core, &conductor, &card, PermissionDecision::Allow).await;
            assert!(sent.unwrap_err().to_string().contains("not sent"));
        };
        let ((err, why), ()) = tokio::join!(call, user);

        let reason = if busy_target {
            "started working"
        } else {
            "limit"
        };
        assert!(err && why.as_str().unwrap().contains(reason), "{why}");
        let got = received(core, &target).await;
        assert!(!got.contains(&"echo nao".to_string()), "{got:?}");
        assert_eq!(resolution(core, &conductor).await["decision"], "expired");
        for id in others.iter().chain([&target, &conductor]) {
            core.cancel_session(id).await.unwrap();
        }
    }
}

#[tokio::test]
async fn os_outros_envios_nao_pedem_nada() {
    let (api, conductor, token, target) = asking(|_| {}).await;
    let core = &api.env.core;
    let ws = core.get_session(&target).await.unwrap().workspace_id;
    for mode in [
        PermissionMode::Ask,
        PermissionMode::Plan,
        PermissionMode::AcceptEdits,
    ] {
        let patch = SessionPatch {
            permission_mode: Some(mode),
            ..Default::default()
        };
        let other = auto_session(core, &ws).await;
        core.update_session(&other, patch).await.unwrap();
        let args = send_to(&other, "echo direto");
        let (err, done) = api.tool(&token, "send_message", args).await;
        assert!(!err && done["approvedByUser"].is_null(), "{done}");
        api.idle(&other).await;
        assert_eq!(received(core, &other).await, ["echo direto"]);
    }
    // quem tem o token do daemon é você
    let args = send_to(&target, "echo meu");
    let (err, done) = api.tool(TOKEN, "send_message", args).await;
    assert!(!err, "{done}");
    // o que o cartão não mostraria nem chega a ser perguntado
    api.idle(&target).await;
    let args = send_to(&target, "echo a\u{e0041}b");
    let (err, why) = api.tool(&token, "send_message", args).await;
    assert!(err && why.as_str().unwrap().contains("U+E0041"), "{why}");
    assert!(
        core.pending_permissions(&conductor)
            .await
            .unwrap()
            .is_empty()
    );
    core.cancel_session(&conductor).await.unwrap();
}

#[tokio::test]
async fn reinicio_descarta_o_pedido_e_avisa_o_conductor() {
    let mut env = env();
    let dir = env._dir.path().to_path_buf();
    let daemon = || {
        let mut config = Config::new(dir.join("data"), dir.join("workspaces"));
        config.pr_check_interval = None;
        config.task_update_delay = Duration::from_millis(50);
        std::fs::create_dir_all(&config.data_dir).unwrap();
        let store = Store::open(config.db_path()).unwrap();
        let fake = aidle_agent::testing::fake_claude_path();
        let agent = ClaudeAdapter::with_program(&fake).with_host(&fake);
        Core::new(config, store, Arc::new(agent))
    };
    env.core = daemon();
    let base = listen(&env.core).await;
    let api = Api {
        env,
        base,
        http: reqwest::Client::new(),
    };
    let core = &api.env.core;
    let (_, conductor, token) = api.conductor().await;
    let ws = ready_workspace(&api.env, "solto").await;
    let target = auto_session(core, &ws.id).await;
    // o turno acaba sozinho em 2 s, com ou sem daemon
    core.send_message(&conductor, "later").await.unwrap();
    api.state(&conductor, SessionState::Running).await;

    let call = api.tool(&token, "send_message", send_to(&target, "echo nao"));
    let user = async {
        card(core, &conductor).await;
        core.shutdown_sessions().await;
    };
    let ((err, why), ()) = tokio::join!(call, user);
    assert!(err, "{why}");

    let next = daemon();
    listen(&next).await;
    next.reconcile_sessions().await.unwrap();
    assert!(
        next.pending_permissions(&conductor)
            .await
            .unwrap()
            .is_empty()
    );
    let resolved = resolution(&next, &conductor).await;
    assert_eq!(resolved["decision"], "expired");
    assert!(resolved["reason"].as_str().unwrap().contains("restarted"));
    let update = eventually("o aviso", async || {
        let events = next.list_session_events(&conductor, 0, 100).await.unwrap();
        events
            .into_iter()
            .find(|e| e.payload["source"] == "task_update")
    })
    .await;
    assert_eq!(update.payload["tasks"][0]["state"], "not_sent");
    assert!(
        update.payload["text"]
            .as_str()
            .unwrap()
            .contains("not sent")
    );
    assert!(received(&next, &target).await.is_empty());
    eventually("o conductor desocupar", async || {
        (!next.is_working(&conductor)).then_some(())
    })
    .await;
    next.shutdown_sessions().await;
}

// ── personagens ─────────────────────────────────────────────────────────────────────────

fn robot(id: &str) -> Value {
    let mut frame = vec![".".repeat(16); 16];
    frame[0] = format!("a{}", ".".repeat(15));
    json!({"format": "aidle.character/1", "id": id, "name": "Robot", "size": [16, 16],
    "palette": {"a": "#00ff00"},
    "states": {
        "idle": {"fps": 2, "frames": [frame, frame]},
        "sleeping": {"fps": 1, "loop": false, "frames": [frame]},
    }})
}

impl Api {
    /// A resposta JSON-RPC inteira de um `tools/call`.
    async fn raw_tool(&self, name: &str, args: Value) -> Value {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": name, "arguments": args}});
        self.call(TOKEN, Method::POST, "/mcp", Some(body)).await.1
    }

    async fn active(&self) -> Value {
        let (_, list) = self.tool(TOKEN, "list_characters", json!({})).await;
        let list = list.as_array().unwrap();
        list.iter().find(|c| c["active"] == true).unwrap()["id"].clone()
    }
}

/// Decodifica o PNG do bloco de imagem: `(largura, altura, pixels RGB)`.
fn image_of(reply: &Value) -> (u32, u32, Vec<u8>) {
    use base64::Engine;
    let block = &reply["result"]["content"][1];
    assert_eq!(block["type"], "image", "{reply}");
    assert_eq!(block["mimeType"], "image/png");
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(block["data"].as_str().unwrap())
        .unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    (info.width, info.height, pixels)
}

#[tokio::test]
async fn tools_list_descreve_as_ferramentas_de_personagem() {
    let api = serve().await;
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
    let (_, reply) = api.call(TOKEN, Method::POST, "/mcp", Some(body)).await;
    let tools = reply["result"]["tools"].as_array().unwrap();
    for (name, required) in [
        ("list_characters", json!(null)),
        ("get_character", json!(["id"])),
        ("save_character", json!(["document"])),
        ("preview_character", json!(null)),
        ("set_active_character", json!(["id"])),
    ] {
        let tool = tools.iter().find(|t| t["name"] == name).expect(name);
        assert!(!tool["description"].as_str().unwrap().is_empty());
        assert_eq!(tool["inputSchema"]["type"], "object");
        assert_eq!(tool["inputSchema"]["required"], required, "{name}");
    }
    // apagar não é coisa da IA
    assert!(!tools.iter().any(|t| {
        let name = t["name"].as_str().unwrap();
        name.contains("delete") && name.contains("character")
    }));
}

#[tokio::test]
async fn personagens_le_salva_e_ativa() {
    let api = serve().await;
    let (_, _, token) = api.conductor().await;

    let (err, list) = api.tool(&token, "list_characters", json!({})).await;
    assert!(!err);
    assert_eq!(list[0]["id"], "goatee");
    assert_eq!(list[0]["builtin"], true);
    assert_eq!(list[0]["active"], true);
    assert_eq!(list[0]["size"], json!([24, 24]));

    let (err, doc) = api
        .tool(&token, "get_character", json!({"id": "goatee"}))
        .await;
    assert!(!err);
    assert_eq!(doc["format"], "aidle.character/1");
    assert!(doc["states"]["idle"]["frames"][0][0].is_string());
    let (err, _) = api
        .tool(&token, "get_character", json!({"id": "nobody"}))
        .await;
    assert!(err);

    let (err, saved) = api
        .tool(&token, "save_character", json!({"document": robot("robo")}))
        .await;
    assert!(!err, "{saved}");
    assert_eq!(saved["id"], "robo");
    assert_eq!(saved["replaced"], false);
    assert_eq!(saved["states"], json!(["idle", "sleeping"]));
    assert!(
        saved["missingStates"]
            .as_array()
            .unwrap()
            .contains(&json!("done"))
    );
    // salvar não ativa
    assert_eq!(api.active().await, "goatee");
    // o documento pode vir como texto, e salvar de novo substitui
    let (err, saved) = api
        .tool(
            &token,
            "save_character",
            json!({"document": robot("robo").to_string()}),
        )
        .await;
    assert!(!err, "{saved}");
    assert_eq!(saved["replaced"], true);

    // o erro diz onde está o pixel errado
    let mut bad = robot("ruim");
    bad["states"]["idle"]["frames"][1][3] = json!("....x...........");
    let (err, message) = api
        .tool(&token, "save_character", json!({"document": bad}))
        .await;
    assert!(err);
    let message = message.as_str().unwrap();
    assert!(
        message.contains("state \"idle\", frame 2, row 4, column 5"),
        "{message}"
    );
    let (err, message) = api
        .tool(
            &token,
            "save_character",
            json!({"document": robot("curly")}),
        )
        .await;
    assert!(err);
    assert!(message.as_str().unwrap().contains("built-in"), "{message}");
    assert_eq!(
        api.raw_tool("save_character", json!({})).await["error"]["code"],
        -32602
    );
    let (_, list) = api.tool(&token, "list_characters", json!({})).await;
    assert_eq!(list.as_array().unwrap().len(), 3);

    let (err, _) = api
        .tool(&token, "set_active_character", json!({"id": "nobody"}))
        .await;
    assert!(err);
    let (err, done) = api
        .tool(&token, "set_active_character", json!({"id": "robo"}))
        .await;
    assert!(!err, "{done}");
    assert_eq!(api.active().await, "robo");
}

#[tokio::test]
async fn preview_devolve_resumo_e_imagem() {
    let api = serve().await;

    // um documento que não foi salvo
    let reply = api
        .raw_tool(
            "preview_character",
            json!({"document": robot("robo"), "scale": 2}),
        )
        .await;
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    let text = reply["result"]["content"][0]["text"].as_str().unwrap();
    let summary: Value = serde_json::from_str(text).unwrap();
    assert_eq!(summary["rows"][0]["state"], "idle");
    assert_eq!(summary["rows"][0]["frames"], 2);
    assert_eq!(summary["rows"][1]["state"], "sleeping");
    let (w, h, pixels) = image_of(&reply);
    assert_eq!(summary["image"]["width"], w);
    assert_eq!(summary["image"]["height"], h);
    assert_eq!((w, h), (8 + 2 * 40, 8 + 2 * (10 + 4 + 32 + 8)));
    // o primeiro pixel do primeiro quadro, depois do rótulo
    let at = (((8 + 14) * w + 8) * 3) as usize;
    assert_eq!(pixels[at..at + 3], [0, 255, 0]);
    let (_, list) = api.tool(TOKEN, "list_characters", json!({})).await;
    assert_eq!(list.as_array().unwrap().len(), 2, "a prévia não salva");

    // por id, só alguns estados
    let reply = api
        .raw_tool(
            "preview_character",
            json!({"id": "goatee", "states": ["done", "talking"]}),
        )
        .await;
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    let text = reply["result"]["content"][0]["text"].as_str().unwrap();
    let summary: Value = serde_json::from_str(text).unwrap();
    assert_eq!(summary["rows"].as_array().unwrap().len(), 1);
    assert_eq!(summary["notDrawn"], json!(["talking"]));
    image_of(&reply);

    // o que não dá
    let mut bad = robot("ruim");
    bad["states"]["idle"]["frames"][0][0] = json!("a");
    for (args, expected) in [
        (json!({"document": bad}), "frame 1, row 1"),
        (json!({"id": "nobody"}), "not found"),
        (
            json!({"id": "goatee", "states": ["talking"]}),
            "does not draw",
        ),
    ] {
        let reply = api.raw_tool("preview_character", args).await;
        assert_eq!(reply["result"]["isError"], true, "{reply}");
        assert_eq!(reply["result"]["content"].as_array().unwrap().len(), 1);
        let text = reply["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains(expected), "{text}");
    }
    for args in [
        json!({}),
        json!({"id": "goatee", "document": robot("robo")}),
        json!({"id": "goatee", "states": ["dancing"]}),
        json!({"id": "goatee", "scale": "big"}),
    ] {
        let reply = api.raw_tool("preview_character", args).await;
        assert_eq!(reply["error"]["code"], -32602, "{reply}");
    }
}
