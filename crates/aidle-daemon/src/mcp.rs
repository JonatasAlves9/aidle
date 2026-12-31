// SPDX-License-Identifier: AGPL-3.0-or-later

//! Servidor MCP do daemon: deixa um agente (o "maestro") delegar tarefas a outros workspaces.
//!
//! É MCP sobre HTTP, sem estado: cada `POST /mcp` traz uma mensagem JSON-RPC e recebe a
//! resposta no corpo (sem SSE, sem sessão). Serve `initialize`, `ping`, `tools/list` e
//! `tools/call`; o resto é recusado.
//!
//! Limites de propósito:
//! - Quem chama tem o token do daemon, como qualquer cliente da API, ou o token restrito da
//!   sessão do conductor, que só abre esta rota. O daemon sabe assim quem está chamando.
//! - O maestro **não** pode usar o modo `auto`: as sessões que ele cria continuam pedindo
//!   permissão a você, na tela, como as outras.
//! - A uma sessão que você pôs em automático, ele só manda mensagem com o seu sim, num cartão
//!   (ver `crate::approvals`).
//! - Há um teto de agentes trabalhando ao mesmo tempo, contra um agente que cria agentes
//!   sem parar.

use std::time::{Duration, Instant};

use aidle_store::{
    EventType, PermissionMode, Session, SessionState, Workspace, WorkspaceFilter, WorkspaceKind,
    WorkspaceState,
};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use crate::characters::format::{CharacterDocument, MAX_BYTES, STATES, parse};
use crate::characters::preview::{self, DEFAULT_SCALE, MAX_SCALE};
use crate::conductor::TASKS_DIR;
use crate::core::Core;
use crate::error::CoreError;
use crate::sessions::NewSessionRequest;
use crate::workspaces::NewWorkspaceRequest;

/// A última versão do protocolo que o servidor conhece; as anteriores são aceitas se o cliente pedir.
const LATEST: &str = "2025-06-18";
const SUPPORTED: [&str; 3] = [LATEST, "2025-03-26", "2024-11-05"];

/// Agentes trabalhando ao mesmo tempo, somando os que você abriu e os do maestro.
pub const MAX_WORKING: usize = 8;
const WORKSPACE_TIMEOUT: Duration = Duration::from_secs(120);
const DEFAULT_WAIT: u64 = 120;
pub(crate) const MAX_WAIT: u64 = 600;
const POLL: Duration = Duration::from_millis(500);
const MAX_PAGE: usize = 50;
const MAX_TEXT: usize = 20_000;

/// Como uma ferramenta falha.
enum Failure {
    /// Argumentos que não fazem sentido: erro de protocolo (`-32602`).
    Invalid(String),
    /// A ferramenta rodou e não conseguiu: o agente lê a mensagem e decide.
    Tool(String),
}

impl From<CoreError> for Failure {
    fn from(e: CoreError) -> Self {
        Failure::Tool(e.to_string())
    }
}

/// O que uma ferramenta devolve: um valor, escrito como texto, e às vezes uma imagem PNG.
struct Output {
    value: Value,
    png: Option<Vec<u8>>,
}

impl From<Value> for Output {
    fn from(value: Value) -> Self {
        Output { value, png: None }
    }
}

type Done = std::result::Result<Value, Failure>;

/// Responde a uma mensagem JSON-RPC. `None` quando era uma notificação (não tem resposta).
/// `caller` é a sessão do conductor, quando a chamada veio com o token restrito dela.
pub async fn handle(core: &Core, msg: Value, caller: Option<&str>) -> Option<Value> {
    let id = msg.get("id").cloned();
    let Some(method) = msg.get("method").and_then(Value::as_str) else {
        return id.map(|id| error(id, -32600, "invalid request: no method"));
    };
    let reply = |result: Value| {
        id.clone()
            .map(|id| json!({"jsonrpc": "2.0", "id": id, "result": result}))
    };
    match method {
        "initialize" => {
            let asked = msg["params"]["protocolVersion"].as_str().unwrap_or(LATEST);
            let version = if SUPPORTED.contains(&asked) {
                asked
            } else {
                LATEST
            };
            reply(json!({
                "protocolVersion": version,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "aidle", "version": env!("CARGO_PKG_VERSION")},
                "instructions": INSTRUCTIONS,
            }))
        }
        "ping" => reply(json!({})),
        "tools/list" => reply(json!({"tools": tools()})),
        "tools/call" => {
            let id = id?;
            let name = msg["params"]["name"].as_str().unwrap_or_default();
            let args = msg["params"].get("arguments").cloned().unwrap_or(json!({}));
            Some(match call(core, name, &args, caller).await {
                Ok(out) => {
                    let mut result = text_result(&out.value, false);
                    if let (Some(png), Some(content)) = (out.png, result["content"].as_array_mut())
                    {
                        content.push(json!({"type": "image", "data": STANDARD.encode(png),
                            "mimeType": "image/png"}));
                    }
                    json!({"jsonrpc": "2.0", "id": id, "result": result})
                }
                Err(Failure::Tool(message)) => {
                    json!({"jsonrpc": "2.0", "id": id, "result": text_result(&json!(message), true)})
                }
                Err(Failure::Invalid(message)) => error(id, -32602, &message),
            })
        }
        // `notifications/initialized` e companhia: nada a responder
        m if m.starts_with("notifications/") => None,
        other => id.map(|id| error(id, -32601, &format!("method not found: {other}"))),
    }
}

pub fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn text_result(value: &Value, is_error: bool) -> Value {
    let text = match value {
        Value::String(s) => s.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    };
    json!({"content": [{"type": "text", "text": text}], "isError": is_error})
}

const INSTRUCTIONS: &str = "Aidle runs coding agents in parallel, each in its own git worktree. \
Use start_task to hand a job to a new agent, wait_for_sessions to wait for it, then \
read_messages or get_session to see what it did. Agents you start ask the user for permission \
like any other, so a session may stop in `waiting_for_user`: tell the user instead of waiting \
for it. The conductor is woken with a `[task update]` message and does not need to wait. \
Use stop_session to interrupt an agent and archive_workspace once its work is kept. \
The *_character tools draw the pixel-art mascot of the app.";

/// O argumento `document` das ferramentas de personagem.
fn document_schema() -> Value {
    json!({"type": "object", "description": format!(
        "A whole character: {{\"format\": \"aidle.character/1\", \"id\": a-z 0-9 - (up to 40), \
         \"name\", \"size\": [width, height] (16 to 32), \"palette\": {{one ASCII character: \
         \"#rrggbb\"}} (up to 24; \".\" is transparent), \"states\": {{state: {{\"fps\": 1 to 12, \
         \"loop\": optional, \"frames\": [1 to 12 frames, each a list of `height` strings of \
         `width` characters]}}}}}}. States: {}; idle is required. Up to {} KB.",
        STATES.join(", "), MAX_BYTES / 1024)})
}

fn tools() -> Vec<Value> {
    let id = json!({"type": "string"});
    vec![
        json!({"name": "list_repositories",
            "description": "The git repositories registered in Aidle.",
            "inputSchema": {"type": "object", "properties": {}}}),
        json!({"name": "list_workspaces",
            "description": "Open workspaces (a worktree and branch each) and their sessions.",
            "inputSchema": {"type": "object", "properties": {"repositoryId": id}}}),
        json!({"name": "start_task",
            "description": "Create a workspace (worktree and branch) in a repository, open a session \
                in it and send it the prompt. Returns at once; use wait_for_sessions to wait. The agent \
                works in its own worktree and asks the user for permission as usual.",
            "inputSchema": {"type": "object", "required": ["prompt"], "properties": {
                "repositoryId": {"type": "string", "description": "Omit it for work that belongs to no \
                    repository: it runs in an empty scratch repository."},
                "prompt": {"type": "string", "description": "What the agent should do. It cannot see this conversation, so be complete."},
                "name": {"type": "string", "description": "Folder and branch name; generated if absent."},
                "baseBranch": {"type": "string", "description": "Defaults to the repository's base branch."},
                "model": {"type": "string"},
                "effort": {"type": "string"},
                "permissionMode": {"type": "string", "enum": ["ask", "plan", "accept-edits"],
                    "description": "Defaults to ask. Automatic mode is not available here."}}}}),
        json!({"name": "send_message",
            "description": "Send a follow-up to a session that is not working. Fails while it is. \
                If the session runs in automatic permission mode, the conductor's message is first \
                shown to the user, and the call waits for them to approve it.",
            "inputSchema": {"type": "object", "required": ["sessionId", "text"], "properties": {
                "sessionId": id, "text": {"type": "string"}}}}),
        json!({"name": "get_session",
            "description": "State of a session, what it waits for from the user, and its last reply.",
            "inputSchema": {"type": "object", "required": ["sessionId"], "properties": {"sessionId": id}}}),
        json!({"name": "read_messages",
            "description": "Messages (yours and the agent's, no tool calls) of a session, oldest first. \
                Page with afterEventId = the nextAfterEventId of the previous page.",
            "inputSchema": {"type": "object", "required": ["sessionId"], "properties": {
                "sessionId": id,
                "afterEventId": {"type": "integer", "minimum": 0},
                "limit": {"type": "integer", "minimum": 1, "maximum": MAX_PAGE}}}}),
        json!({"name": "wait_for_sessions",
            "description": "Wait until none of the sessions is working, or the timeout. A session that \
                needs the user's permission or an answer counts as stopped (needsUser).",
            "inputSchema": {"type": "object", "required": ["sessionIds"], "properties": {
                "sessionIds": {"type": "array", "items": id, "minItems": 1, "maxItems": MAX_WORKING},
                "timeoutSeconds": {"type": "integer", "minimum": 1, "maximum": MAX_WAIT,
                    "description": format!("Defaults to {DEFAULT_WAIT}.")}}}}),
        json!({"name": "stop_session",
            "description": "Interrupt the turn a session is working on. The conversation stays and \
                can be continued with send_message.",
            "inputSchema": {"type": "object", "required": ["sessionId"], "properties": {"sessionId": id}}}),
        json!({"name": "archive_workspace",
            "description": "Remove a workspace's worktree and close its sessions; the branch stays. \
                Refused while a session is working or with uncommitted changes. Ask the user first.",
            "inputSchema": {"type": "object", "required": ["workspaceId"], "properties": {"workspaceId": id}}}),
        json!({"name": "list_characters",
            "description": "The mascot characters: the built-in ones and the user's, with size and \
                which one is active.",
            "inputSchema": {"type": "object", "properties": {}}}),
        json!({"name": "get_character",
            "description": "The whole document of a character, to study it or to start a new one \
                from it (give the copy another id).",
            "inputSchema": {"type": "object", "required": ["id"], "properties": {"id": id}}}),
        json!({"name": "save_character",
            "description": "Validate a character and store it as one of the user's, replacing the \
                one with the same id. Built-in ids are refused. It does not make it the active one. \
                A mistake is reported with its state, frame, row and column.",
            "inputSchema": {"type": "object", "required": ["document"], "properties": {
                "document": document_schema()}}}),
        json!({"name": "preview_character",
            "description": "See a character: returns a PNG sprite sheet with one labeled row per \
                state and one column per frame, on a gray checkerboard where it is transparent. \
                Give either the id of a stored character or a document that need not be saved.",
            "inputSchema": {"type": "object", "properties": {
                "id": id,
                "document": document_schema(),
                "states": {"type": "array", "items": {"type": "string", "enum": STATES},
                    "description": "Only these rows; all the drawn ones by default."},
                "scale": {"type": "integer", "minimum": 1, "maximum": MAX_SCALE,
                    "description": format!("Screen pixels per art pixel, {DEFAULT_SCALE} by \
                        default; lowered if the image would be too big.")}}}}),
        json!({"name": "set_active_character",
            "description": "Make a character the one the app shows. Only when the user asks for it.",
            "inputSchema": {"type": "object", "required": ["id"], "properties": {"id": id}}}),
    ]
}

async fn call(
    core: &Core,
    name: &str,
    args: &Value,
    caller: Option<&str>,
) -> std::result::Result<Output, Failure> {
    let value = match name {
        "preview_character" => return preview_character(core, args).await,
        "list_repositories" => list_repositories(core).await,
        "list_workspaces" => list_workspaces(core, args).await,
        "start_task" => start_task(core, args, caller).await,
        "send_message" => send_message(core, args, caller).await,
        "get_session" => get_session(core, args).await,
        "read_messages" => read_messages(core, args).await,
        "wait_for_sessions" => wait_for_sessions(core, args).await,
        "stop_session" => stop_session(core, args).await,
        "archive_workspace" => archive_workspace(core, args).await,
        "list_characters" => list_characters(core).await,
        "get_character" => get_character(core, args).await,
        "save_character" => save_character(core, args).await,
        "set_active_character" => set_active_character(core, args).await,
        other => Err(Failure::Invalid(format!("unknown tool: {other}"))),
    };
    value.map(Output::from)
}

// ── argumentos ──────────────────────────────────────────────────────────────────────────

fn text<'a>(args: &'a Value, key: &str) -> std::result::Result<&'a str, Failure> {
    match args.get(key).and_then(Value::as_str).map(str::trim) {
        Some(v) if !v.is_empty() => Ok(v),
        _ => Err(Failure::Invalid(format!("`{key}` is required"))),
    }
}

fn opt<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
}

fn number(args: &Value, key: &str) -> std::result::Result<Option<u64>, Failure> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or_else(|| Failure::Invalid(format!("`{key}` must be a non-negative integer"))),
    }
}

fn shorten(text: &str) -> String {
    match text.char_indices().nth(MAX_TEXT) {
        Some((at, _)) => format!("{}… [cut at {MAX_TEXT} characters]", &text[..at]),
        None => text.to_string(),
    }
}

// ── ferramentas ─────────────────────────────────────────────────────────────────────────

async fn list_repositories(core: &Core) -> Done {
    let repos = core.list_repositories().await?;
    Ok(json!(
        repos
            .iter()
            .map(|r| json!({"id": r.id, "name": r.name, "path": r.path, "baseBranch": r.default_branch}))
            .collect::<Vec<_>>()
    ))
}

fn workspace_json(w: &Workspace, sessions: &[Session]) -> Value {
    json!({
        "id": w.id, "repositoryId": w.repository_id, "name": w.name, "title": w.title,
        "branch": w.branch, "baseBranch": w.base_branch, "path": w.path,
        "state": w.state, "status": w.status,
        "sessions": sessions.iter().filter(|s| s.workspace_id == w.id)
            .map(|s| json!({"id": s.id, "title": s.title, "state": s.state})).collect::<Vec<_>>(),
    })
}

async fn list_workspaces(core: &Core, args: &Value) -> Done {
    let filter = WorkspaceFilter {
        repository_id: opt(args, "repositoryId").map(String::from),
        include_archived: false,
    };
    let workspaces = core.list_workspaces(filter).await?;
    let sessions = core.list_all_sessions().await?;
    Ok(json!(
        workspaces
            .iter()
            .filter(|w| w.kind == WorkspaceKind::Work)
            .map(|w| workspace_json(w, &sessions))
            .collect::<Vec<_>>()
    ))
}

fn ensure_room(core: &Core) -> std::result::Result<(), Failure> {
    room(core).map_err(Failure::Tool)
}

/// Há lugar para mais um agente trabalhando?
pub(crate) fn room(core: &Core) -> std::result::Result<(), String> {
    let working = core.working_sessions();
    if working >= MAX_WORKING {
        return Err(format!(
            "{working} agents are working already (the limit is {MAX_WORKING}). \
             Wait for some to finish with wait_for_sessions."
        ));
    }
    Ok(())
}

/// Espera o worktree ficar pronto (ou falhar).
async fn until_ready(core: &Core, id: &str) -> std::result::Result<Workspace, Failure> {
    use WorkspaceState::{Failed, Ready};
    let started = Instant::now();
    loop {
        let w = core.get_workspace(id).await?;
        match w.state {
            Ready => return Ok(w),
            Failed => {
                return Err(Failure::Tool(format!(
                    "the workspace could not be created: {}",
                    w.failure_reason.as_deref().unwrap_or("unknown reason")
                )));
            }
            _ if started.elapsed() > WORKSPACE_TIMEOUT => {
                return Err(Failure::Tool(format!(
                    "the workspace {id} is still being created after {}s; \
                     check it later with list_workspaces",
                    WORKSPACE_TIMEOUT.as_secs()
                )));
            }
            _ => tokio::time::sleep(POLL).await,
        }
    }
}

fn permission_mode(args: &Value) -> std::result::Result<PermissionMode, Failure> {
    match opt(args, "permissionMode") {
        None | Some("ask") => Ok(PermissionMode::Ask),
        Some("plan") => Ok(PermissionMode::Plan),
        Some("accept-edits") => Ok(PermissionMode::AcceptEdits),
        Some("auto") => Err(Failure::Tool(
            "automatic permission mode is not available through MCP: the user approves what \
             the agents you start want to run"
                .into(),
        )),
        Some(other) => Err(Failure::Invalid(format!(
            "`permissionMode` must be ask, plan or accept-edits, not {other}"
        ))),
    }
}

async fn start_task(core: &Core, args: &Value, caller: Option<&str>) -> Done {
    let prompt = text(args, "prompt")?;
    let mode = permission_mode(args)?;
    ensure_room(core)?;
    let repository_id = match opt(args, "repositoryId") {
        Some(id) => id.to_string(),
        None => core.scratch_repository(TASKS_DIR).await?.id,
    };

    let request = NewWorkspaceRequest {
        repository_id,
        name: opt(args, "name").map(String::from),
        base_branch: opt(args, "baseBranch").map(String::from),
        branch: None,
    };
    let created = core
        .create_workspace_as(request, WorkspaceKind::Work, caller.map(String::from))
        .await?;
    let ws = until_ready(core, &created.id).await?;
    let session = core
        .create_session(NewSessionRequest {
            workspace_id: ws.id.clone(),
            model: opt(args, "model").map(String::from),
            effort: opt(args, "effort").map(String::from),
            permission_mode: Some(mode),
            title: None,
        })
        .await?;
    core.send_message(&session.id, prompt).await?;
    Ok(json!({
        "workspaceId": ws.id, "sessionId": session.id, "name": ws.name,
        "branch": ws.branch, "path": ws.path, "state": "working",
    }))
}

async fn send_message(core: &Core, args: &Value, caller: Option<&str>) -> Done {
    let id = text(args, "sessionId")?;
    let message = text(args, "text")?;
    // O conductor chama sem pedir permissão: a uma sessão automática, só com o seu sim.
    if let Some(conductor) = caller {
        let target = core.get_session(id).await?;
        if target.permission_mode == PermissionMode::Auto {
            return send_with_approval(core, conductor, &target, message).await;
        }
    }
    ensure_room(core)?;
    core.send_message(id, message).await?;
    Ok(json!({"sessionId": id, "state": "working"}))
}

/// Não adianta perguntar o que não vai dar para enviar. O limite de agentes fica para a hora do
/// envio: até você responder, muda.
async fn send_with_approval(core: &Core, conductor: &str, target: &Session, message: &str) -> Done {
    if target.state == SessionState::Archived {
        return Err(Failure::Tool("the session is archived".into()));
    }
    if core.is_working(&target.id) {
        return Err(Failure::Tool(crate::sessions::BUSY.into()));
    }
    let workspace = core.get_workspace(&target.workspace_id).await?;
    if workspace.state != WorkspaceState::Ready {
        return Err(Failure::Tool("the workspace is not ready".into()));
    }
    if let Some(c) = crate::approvals::hidden_character(message) {
        return Err(Failure::Tool(format!(
            "the text has a character the user would not see (U+{:04X}); remove it and send again",
            u32::from(c)
        )));
    }
    core.ask_to_send(conductor, target, &workspace, message)
        .await
        .map_err(|why| Failure::Tool(format!("the message was not sent: {why}")))?;
    Ok(json!({"sessionId": target.id, "state": "working", "approvedByUser": true}))
}

async fn stop_session(core: &Core, args: &Value) -> Done {
    let id = text(args, "sessionId")?;
    let session = core.get_session(id).await?;
    if core.get_workspace(&session.workspace_id).await?.kind == WorkspaceKind::Conductor {
        return Err(Failure::Tool(
            "the conductor's own session cannot be stopped from here".into(),
        ));
    }
    core.cancel_session(id).await?;
    let state = core.get_session(id).await?.state;
    Ok(json!({"sessionId": id, "state": state}))
}

/// Sem `force`: descartar trabalho não commitado é coisa para você, na tela.
async fn archive_workspace(core: &Core, args: &Value) -> Done {
    let id = text(args, "workspaceId")?;
    if core
        .list_sessions(id)
        .await?
        .iter()
        .any(|s| core.is_working(&s.id))
    {
        return Err(Failure::Tool(
            "a session of this workspace is still working; use stop_session first".into(),
        ));
    }
    let done = core.archive_workspace(id, false).await?;
    Ok(json!({"workspaceId": id, "state": done.workspace.state, "warning": done.warning}))
}

/// Estado de uma sessão para o maestro.
async fn summary(core: &Core, id: &str) -> std::result::Result<Value, CoreError> {
    let s = core.get_session(id).await?;
    let pending = core.pending_permissions(id).await?;
    let last = core.last_assistant_message(id).await?;
    let waiting = s.state == SessionState::WaitingForUser;
    Ok(json!({
        "sessionId": s.id, "workspaceId": s.workspace_id, "title": s.title, "state": s.state,
        "working": core.is_working(id) && !waiting,
        "needsUser": waiting,
        "pendingRequests": pending.iter().map(|p| json!({
            "tool": p.payload["toolName"], "description": p.payload["description"]})).collect::<Vec<_>>(),
        "lastAssistantMessage": last.map(|e| json!({
            "eventId": e.id, "text": shorten(e.payload["text"].as_str().unwrap_or_default())})),
    }))
}

async fn get_session(core: &Core, args: &Value) -> Done {
    Ok(summary(core, text(args, "sessionId")?).await?)
}

async fn read_messages(core: &Core, args: &Value) -> Done {
    let id = text(args, "sessionId")?;
    let mut after = number(args, "afterEventId")?.unwrap_or(0) as i64;
    let limit = (number(args, "limit")?.unwrap_or(20) as usize).clamp(1, MAX_PAGE);
    core.get_session(id).await?;
    let mut messages = vec![];
    let mut next = after;
    'pages: loop {
        // O log tem chamadas de ferramenta no meio; lê em blocos até juntar mensagens bastantes.
        let events = core.list_session_events(id, after, 200).await?;
        if events.is_empty() {
            break;
        }
        for e in &events {
            after = e.id;
            let role = match e.event_type {
                EventType::UserMessage => "user",
                EventType::AssistantMessage => "assistant",
                _ => continue,
            };
            let body = e.payload["text"].as_str().unwrap_or_default();
            if body.trim().is_empty() {
                continue;
            }
            messages.push(json!({"eventId": e.id, "role": role, "text": shorten(body)}));
            next = e.id;
            if messages.len() == limit {
                break 'pages;
            }
        }
        next = after;
    }
    Ok(json!({"messages": messages, "nextAfterEventId": next}))
}

async fn wait_for_sessions(core: &Core, args: &Value) -> Done {
    let ids: Vec<&str> = args
        .get("sessionIds")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if ids.is_empty() || ids.len() > MAX_WORKING {
        return Err(Failure::Invalid(format!(
            "`sessionIds` takes 1 to {MAX_WORKING} session ids"
        )));
    }
    let timeout = number(args, "timeoutSeconds")?
        .unwrap_or(DEFAULT_WAIT)
        .clamp(1, MAX_WAIT);
    let deadline = Instant::now() + Duration::from_secs(timeout);
    let mut timed_out = false;
    loop {
        let mut working = false;
        for id in &ids {
            let waiting = core
                .get_session(id)
                .await
                .is_ok_and(|s| s.state == SessionState::WaitingForUser);
            working |= core.is_working(id) && !waiting;
        }
        if !working {
            break;
        }
        if Instant::now() >= deadline {
            timed_out = true;
            break;
        }
        tokio::time::sleep(POLL).await;
    }
    let mut sessions = vec![];
    for id in &ids {
        sessions.push(match summary(core, id).await {
            Ok(v) => v,
            Err(e) => json!({"sessionId": id, "error": e.to_string()}),
        });
    }
    Ok(json!({"timedOut": timed_out, "sessions": sessions}))
}

// ── personagens ─────────────────────────────────────────────────────────────────────────

async fn list_characters(core: &Core) -> Done {
    let list = core.list_characters().await?;
    Ok(json!(
        list.iter()
            .map(|c| json!({"id": c.id, "name": c.name, "size": c.size,
                "builtin": c.builtin, "active": c.active}))
            .collect::<Vec<_>>()
    ))
}

/// O texto do arquivo, como foi gravado.
async fn get_character(core: &Core, args: &Value) -> Done {
    Ok(Value::String(core.get_character(text(args, "id")?).await?))
}

/// O `document` dos argumentos, validado, com os bytes a gravar. Alguns modelos mandam o
/// objeto como texto: vale também.
fn document(args: &Value) -> std::result::Result<(CharacterDocument, Vec<u8>), Failure> {
    let bytes = match args.get("document") {
        Some(Value::String(s)) => s.clone().into_bytes(),
        Some(v @ Value::Object(_)) => {
            // indentado para quem abrir o arquivo, a menos que isso estoure o limite
            let pretty = serde_json::to_vec_pretty(v).unwrap_or_default();
            if pretty.len() <= MAX_BYTES {
                pretty
            } else {
                v.to_string().into_bytes()
            }
        }
        _ => return Err(Failure::Invalid("`document` must be an object".into())),
    };
    let doc = parse(&bytes).map_err(Failure::Tool)?;
    Ok((doc, bytes))
}

async fn save_character(core: &Core, args: &Value) -> Done {
    let (doc, bytes) = document(args)?;
    let created = core.save_character(&doc.id, bytes).await?;
    let drawn = preview::drawn_states(&doc);
    // `talking` é opcional: o resto é o que o mascote usa no dia a dia
    let missing: Vec<_> = STATES
        .into_iter()
        .filter(|s| *s != "talking" && !drawn.contains(s))
        .collect();
    Ok(
        json!({"id": doc.id, "name": doc.name, "size": doc.size, "states": drawn,
        "missingStates": missing, "replaced": !created}),
    )
}

async fn preview_character(core: &Core, args: &Value) -> std::result::Result<Output, Failure> {
    let doc = match (opt(args, "id"), args.get("document")) {
        (Some(id), None | Some(Value::Null)) => {
            let source = core.get_character(id).await?;
            parse(source.as_bytes()).map_err(Failure::Tool)?
        }
        (None, Some(_)) => document(args)?.0,
        _ => {
            return Err(Failure::Invalid(
                "give exactly one of `id` or `document`".into(),
            ));
        }
    };
    let scale = number(args, "scale")?.map(|s| s.min(u64::from(MAX_SCALE)) as u32);

    let drawn = preview::drawn_states(&doc);
    let mut rows = drawn.clone();
    let mut missing = vec![];
    if let Some(asked) = args.get("states").filter(|v| !v.is_null()) {
        let asked: Option<Vec<&str>> = asked
            .as_array()
            .and_then(|a| a.iter().map(Value::as_str).collect());
        let asked = asked
            .filter(|a| !a.is_empty() && a.iter().all(|s| STATES.contains(s)))
            .ok_or_else(|| {
                Failure::Invalid(format!("`states` takes some of: {}", STATES.join(", ")))
            })?;
        rows.retain(|s| asked.contains(s));
        missing = asked.into_iter().filter(|s| !drawn.contains(s)).collect();
        if rows.is_empty() {
            return Err(Failure::Tool(format!(
                "this character does not draw {}; it has: {}",
                missing.join(", "),
                drawn.join(", ")
            )));
        }
    }

    let summary: Vec<_> = rows
        .iter()
        .map(|name| {
            let a = &doc.states[*name];
            json!({"state": name, "frames": a.frames.len(), "fps": a.fps,
                "loop": a.looped.unwrap_or(true)})
        })
        .collect();
    let (doc, drawing) = tokio::task::spawn_blocking(move || {
        let drawing = preview::render(&doc, &rows, scale);
        (doc, drawing)
    })
    .await
    .map_err(|e| Failure::Tool(e.to_string()))?;
    let drawing = drawing.map_err(Failure::Tool)?;
    let mut value = json!({"id": doc.id, "name": doc.name, "size": doc.size,
        "colors": doc.palette.len(), "rows": summary,
        "image": {"width": drawing.width, "height": drawing.height, "scale": drawing.scale}});
    if !missing.is_empty() {
        value["notDrawn"] = json!(missing);
    }
    Ok(Output {
        value,
        png: Some(drawing.png),
    })
}

async fn set_active_character(core: &Core, args: &Value) -> Done {
    let id = text(args, "id")?;
    core.set_active_character(id).await?;
    Ok(json!({"id": id, "active": true}))
}
