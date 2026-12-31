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
//! - Há um teto de agentes trabalhando ao mesmo tempo, contra um agente que cria agentes
//!   sem parar.

use std::time::{Duration, Instant};

use aidle_store::{
    EventType, PermissionMode, Session, SessionState, Workspace, WorkspaceFilter, WorkspaceKind,
};
use serde_json::{Value, json};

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
const MAX_WAIT: u64 = 600;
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
                Ok(value) => {
                    json!({"jsonrpc": "2.0", "id": id, "result": text_result(&value, false)})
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
Use stop_session to interrupt an agent and archive_workspace once its work is kept.";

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
            "description": "Send a follow-up to a session that is not working. Fails while it is.",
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
    ]
}

async fn call(core: &Core, name: &str, args: &Value, caller: Option<&str>) -> Done {
    match name {
        "list_repositories" => list_repositories(core).await,
        "list_workspaces" => list_workspaces(core, args).await,
        "start_task" => start_task(core, args, caller).await,
        "send_message" => send_message(core, args, caller).await,
        "get_session" => get_session(core, args).await,
        "read_messages" => read_messages(core, args).await,
        "wait_for_sessions" => wait_for_sessions(core, args).await,
        "stop_session" => stop_session(core, args).await,
        "archive_workspace" => archive_workspace(core, args).await,
        other => Err(Failure::Invalid(format!("unknown tool: {other}"))),
    }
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
    let working = core.working_sessions();
    if working >= MAX_WORKING {
        return Err(Failure::Tool(format!(
            "{working} agents are working already (the limit is {MAX_WORKING}). \
             Wait for some to finish with wait_for_sessions."
        )));
    }
    Ok(())
}

/// Espera o worktree ficar pronto (ou falhar).
async fn until_ready(core: &Core, id: &str) -> std::result::Result<Workspace, Failure> {
    use aidle_store::WorkspaceState::{Failed, Ready};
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
    // O conductor chama sem pedir permissão: mandar a uma sessão automática rodaria sem você ver.
    if caller.is_some() && core.get_session(id).await?.permission_mode == PermissionMode::Auto {
        return Err(Failure::Tool(
            "this session runs in automatic permission mode; only the user can send it messages"
                .into(),
        ));
    }
    ensure_room(core)?;
    core.send_message(id, message).await?;
    Ok(json!({"sessionId": id, "state": "working"}))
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
