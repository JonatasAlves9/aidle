// SPDX-License-Identifier: AGPL-3.0-or-later
use std::path::PathBuf;

use aidle_agent::PermissionDecision;
use aidle_host::MergeMethod;
use aidle_store::{
    RepositoryPatch, Session, SessionPatch, SessionState, WorkspaceFilter, WorkspaceStatus,
};
use axum::Extension;
use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, JsonRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::Value;

use super::AppState;
use super::auth::McpCaller;
use super::dto::*;
use super::error::{ApiError, ApiResult};
use crate::attachments::AttachmentDto;
use crate::catalog::{CatalogDto, McpScopeDto, McpServerBody};
use crate::core::Core;
use crate::editors::{EditorDto, OpenWorkspaceBody};
use crate::error::CoreError;
use crate::files::{ArtifactDto, ChangeDto, ExportedDto, FileContentDto, FileDiffDto};
use crate::pull_requests::{NewPullRequestRequest, PullRequestStatusDto};
use crate::requirements::RequirementsDto;
use crate::sessions::NewSessionRequest;
use crate::terminals::{NewTerminalRequest, Terminal, TerminalKind};
use crate::workspaces::NewWorkspaceRequest;

type Body<T> = Result<Json<T>, JsonRejection>;

fn body<T>(b: Body<T>) -> ApiResult<T> {
    Ok(b?.0)
}

/// Limite padrão e máximo de eventos por página.
const EVENTS_DEFAULT: u32 = 500;
const EVENTS_MAX: u32 = 2000;

/// Sessão com o custo e os pedidos pendentes.
pub(super) async fn session_view(core: &Core, s: Session) -> ApiResult<SessionDto> {
    let cost = core.session_cost_usd(&s.id).await?;
    let pending = core.pending_permissions(&s.id).await?;
    let routine = core.routine_name_of(&s.id).await?;
    Ok(SessionDto::new(s, cost, pending, routine))
}

async fn session_views(core: &Core, sessions: Vec<Session>) -> ApiResult<Vec<SessionDto>> {
    let mut out = Vec::with_capacity(sessions.len());
    for s in sessions {
        out.push(session_view(core, s).await?);
    }
    Ok(out)
}

// ── requisitos ──────────────────────────────────────────────────────────────────────────

pub async fn requirements(State(st): State<AppState>) -> Json<RequirementsDto> {
    Json(st.core.requirements().await)
}

// ── snapshot ────────────────────────────────────────────────────────────────────────────

pub async fn snapshot(State(st): State<AppState>) -> ApiResult<Json<SnapshotDto>> {
    let core = &st.core;
    // Lido antes do resto: o que mudar depois chega pelo WebSocket com id maior.
    let last_event_id = core.last_event_id().await?;
    let repositories = core.list_repositories().await?;
    let workspaces = core.list_workspaces(WorkspaceFilter::default()).await?;
    let sections = core.list_sections().await?;
    let sessions = core
        .list_all_sessions()
        .await?
        .into_iter()
        .filter(|s| s.state != SessionState::Archived)
        .collect();
    Ok(Json(SnapshotDto {
        last_event_id,
        repositories: repositories.into_iter().map(Into::into).collect(),
        sections: sections.into_iter().map(Into::into).collect(),
        workspaces: workspaces.into_iter().map(Into::into).collect(),
        sessions: session_views(core, sessions).await?,
    }))
}

pub async fn history(State(st): State<AppState>) -> ApiResult<Json<Vec<WorkspaceHistoryDto>>> {
    let v = st.core.workspace_history().await?;
    Ok(Json(v.into_iter().map(Into::into).collect()))
}

// ── busca ───────────────────────────────────────────────────────────────────────────────

const SEARCH_DEFAULT: usize = 20;
const SEARCH_MAX: usize = 50;

#[derive(Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    q: String,
    limit: Option<usize>,
}

pub async fn search(
    State(st): State<AppState>,
    q: Result<Query<SearchQuery>, QueryRejection>,
) -> ApiResult<Json<Vec<SearchHitDto>>> {
    let q = q?.0;
    let limit = q.limit.unwrap_or(SEARCH_DEFAULT).clamp(1, SEARCH_MAX);
    let v = st.core.search_messages(&q.q, limit).await?;
    Ok(Json(v.into_iter().map(Into::into).collect()))
}

// ── conductor ───────────────────────────────────────────────────────────────────────────

/// Devolve o conductor, criando o workspace e a conversa dele no primeiro uso.
pub async fn conductor(State(st): State<AppState>) -> ApiResult<Json<ConductorResponse>> {
    let c = st.core.get_or_create_conductor().await?;
    Ok(Json(ConductorResponse {
        name: crate::conductor::NAME.into(),
        workspace: c.workspace.into(),
        session: session_view(&st.core, c.session).await?,
    }))
}

#[derive(Deserialize)]
pub struct CuriositiesQuery {
    lang: String,
    month: u8,
    day: u8,
}

/// O "Neste dia" para o mascote. Aceita só idioma e data: nada do usuário vai à Wikipedia.
pub async fn curiosities(
    State(st): State<AppState>,
    q: Result<Query<CuriositiesQuery>, QueryRejection>,
) -> ApiResult<Json<Vec<crate::curiosities::CuriosityDto>>> {
    let q = q?.0;
    Ok(Json(st.core.curiosities(&q.lang, q.month, q.day).await?))
}

// ── personagens ─────────────────────────────────────────────────────────────────────────

/// O documento sai como foi gravado, para exportar devolver o mesmo arquivo.
fn character_document(text: String) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], text).into_response()
}

pub async fn list_characters(
    State(st): State<AppState>,
) -> ApiResult<Json<Vec<CharacterSummaryDto>>> {
    let v = st.core.list_characters().await?;
    Ok(Json(v.into_iter().map(Into::into).collect()))
}

pub async fn get_character(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    Ok(character_document(st.core.get_character(&id).await?))
}

pub async fn active_character(State(st): State<AppState>) -> ApiResult<Response> {
    Ok(character_document(st.core.active_character().await?))
}

pub async fn set_active_character(
    State(st): State<AppState>,
    b: Body<ActiveCharacterBody>,
) -> ApiResult<StatusCode> {
    st.core.set_active_character(&body(b)?.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Os bytes vão direto ao validador, cuja mensagem é mais útil que a do extrator de JSON.
pub async fn save_character(
    State(st): State<AppState>,
    Path(id): Path<String>,
    data: Result<Bytes, BytesRejection>,
) -> ApiResult<StatusCode> {
    let data = data.map_err(|e| ApiError::new(e.status(), "invalid", e.body_text()))?;
    let created = st.core.save_character(&id, data.to_vec()).await?;
    Ok(if created {
        StatusCode::CREATED
    } else {
        StatusCode::NO_CONTENT
    })
}

pub async fn export_character(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<ExportedDto>> {
    Ok(Json(st.core.export_character(&id).await?))
}

pub async fn delete_character(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    st.core.delete_character(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ── MCP ─────────────────────────────────────────────────────────────────────────────────

/// O servidor MCP do daemon (ver `crate::mcp`): uma mensagem JSON-RPC por requisição.
pub async fn mcp(
    State(st): State<AppState>,
    caller: Option<Extension<McpCaller>>,
    body: Body<Value>,
) -> Response {
    let rpc_error = |code, message| {
        (
            StatusCode::BAD_REQUEST,
            Json(crate::mcp::error(Value::Null, code, message)),
        )
            .into_response()
    };
    let Ok(Json(msg)) = body else {
        return rpc_error(-32700, "parse error: expected one JSON-RPC message");
    };
    if msg.is_array() {
        return rpc_error(-32600, "batches are not supported");
    }
    let caller = caller.map(|Extension(McpCaller(id))| id);
    match crate::mcp::handle(&st.core, msg, caller.as_deref()).await {
        Some(reply) => Json(reply).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

// ── aidle.json ──────────────────────────────────────────────────────────────────────────

pub async fn workspace_config(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<RepoConfigDto>> {
    Ok(Json(st.core.workspace_config(&id).await?.into()))
}

pub async fn trust_workspace_config(
    State(st): State<AppState>,
    Path(id): Path<String>,
    b: Body<TrustConfigBody>,
) -> ApiResult<Json<RepoConfigDto>> {
    let content = body(b)?.content;
    Ok(Json(
        st.core.trust_workspace_config(&id, content).await?.into(),
    ))
}

// ── rotinas ─────────────────────────────────────────────────────────────────────────────

pub async fn list_routines(State(st): State<AppState>) -> ApiResult<Json<Vec<RoutineDto>>> {
    let v = st.core.list_routines().await?;
    Ok(Json(
        v.into_iter()
            .map(|(r, last)| RoutineDto::new(r, last))
            .collect(),
    ))
}

pub async fn create_routine(
    State(st): State<AppState>,
    b: Body<RoutineBody>,
) -> ApiResult<(StatusCode, Json<RoutineDto>)> {
    let routine = st.core.create_routine(body(b)?.into()).await?;
    Ok((StatusCode::CREATED, Json(RoutineDto::new(routine, None))))
}

pub async fn update_routine(
    State(st): State<AppState>,
    Path(id): Path<String>,
    b: Body<RoutineBody>,
) -> ApiResult<Json<RoutineDto>> {
    let routine = st.core.update_routine(&id, body(b)?.into()).await?;
    let last = st.core.list_routine_runs(&id).await?.into_iter().next();
    Ok(Json(RoutineDto::new(routine, last)))
}

pub async fn delete_routine(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    st.core.delete_routine(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn run_routine(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<(StatusCode, Json<RoutineRunDto>)> {
    let run = st.core.run_routine(&id).await?;
    Ok((StatusCode::ACCEPTED, Json(run.into())))
}

pub async fn list_routine_runs(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<RoutineRunDto>>> {
    let v = st.core.list_routine_runs(&id).await?;
    Ok(Json(v.into_iter().map(Into::into).collect()))
}

// ── repositórios ────────────────────────────────────────────────────────────────────────

pub async fn list_repositories(State(st): State<AppState>) -> ApiResult<Json<Vec<RepositoryDto>>> {
    let v = st.core.list_repositories().await?;
    Ok(Json(v.into_iter().map(Into::into).collect()))
}

pub async fn register_repository(
    State(st): State<AppState>,
    b: Body<RegisterRepositoryBody>,
) -> ApiResult<(StatusCode, Json<RepositoryDto>)> {
    let path = PathBuf::from(body(b)?.path);
    if !path.is_absolute() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "invalid",
            "use um caminho absoluto",
        ));
    }
    let repo = st.core.register_repository(&path).await?;
    Ok((StatusCode::CREATED, Json(repo.into())))
}

pub async fn get_repository(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<RepositoryDto>> {
    Ok(Json(st.core.get_repository(&id).await?.into()))
}

pub async fn list_branches(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<String>>> {
    Ok(Json(st.core.list_branches(&id).await?))
}

pub async fn update_repository(
    State(st): State<AppState>,
    Path(id): Path<String>,
    b: Body<RepositoryPatchBody>,
) -> ApiResult<Json<RepositoryDto>> {
    let b = body(b)?;
    let patch = RepositoryPatch {
        name: b.name,
        remote_url: None,
        default_branch: b.default_branch,
        setup_script: b.setup_script,
        run_script: b.run_script,
        archive_script: b.archive_script,
        copy_files: b.copy_files,
        memory: b.memory,
        named_scripts: b
            .named_scripts
            .map(|l| l.into_iter().map(Into::into).collect()),
    };
    Ok(Json(st.core.update_repository(&id, patch).await?.into()))
}

pub async fn delete_repository(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    st.core.delete_repository(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ── anexos ──────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct AttachmentQuery {
    name: String,
}

pub async fn add_attachment(
    State(st): State<AppState>,
    Path(id): Path<String>,
    query: Result<Query<AttachmentQuery>, QueryRejection>,
    data: Result<Bytes, BytesRejection>,
) -> ApiResult<(StatusCode, Json<AttachmentDto>)> {
    let name = query?.0.name;
    let data = data.map_err(|_| {
        ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "invalid",
            "the file is larger than 10 MB",
        )
    })?;
    let saved = st.core.add_attachment(&id, &name, data.to_vec()).await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

// ── workspaces ──────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceQuery {
    repository_id: Option<String>,
    #[serde(default)]
    include_archived: bool,
}

pub async fn list_workspaces(
    State(st): State<AppState>,
    q: Result<Query<WorkspaceQuery>, QueryRejection>,
) -> ApiResult<Json<Vec<WorkspaceDto>>> {
    let q = q?.0;
    let v = st
        .core
        .list_workspaces(WorkspaceFilter {
            repository_id: q.repository_id,
            include_archived: q.include_archived,
        })
        .await?;
    Ok(Json(v.into_iter().map(Into::into).collect()))
}

pub async fn create_workspace(
    State(st): State<AppState>,
    b: Body<CreateWorkspaceBody>,
) -> ApiResult<(StatusCode, Json<WorkspaceDto>)> {
    let b = body(b)?;
    let ws = st
        .core
        .create_workspace(NewWorkspaceRequest {
            repository_id: b.repository_id,
            name: b.name,
            base_branch: b.base_branch,
            branch: b.branch,
        })
        .await?;
    // 202: o worktree e o setup continuam em segundo plano.
    Ok((StatusCode::ACCEPTED, Json(ws.into())))
}

pub async fn get_workspace(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<WorkspaceDto>> {
    Ok(Json(st.core.get_workspace(&id).await?.into()))
}

pub async fn update_workspace(
    State(st): State<AppState>,
    Path(id): Path<String>,
    b: Body<WorkspacePatchBody>,
) -> ApiResult<Json<WorkspaceDto>> {
    let patch = body(b)?;
    // A seção primeiro: se ela não existir, nada muda.
    if let Some(section) = patch.section_id {
        st.core.set_workspace_section(&id, section).await?;
    }
    let ws = match patch.status {
        Some(status) => st.core.set_workspace_status(&id, status).await?,
        None => st.core.get_workspace(&id).await?,
    };
    Ok(Json(ws.into()))
}

pub async fn create_section(
    State(st): State<AppState>,
    b: Body<SectionBody>,
) -> ApiResult<(StatusCode, Json<SectionDto>)> {
    let section = st.core.create_section(&body(b)?.name).await?;
    Ok((StatusCode::CREATED, Json(section.into())))
}

pub async fn rename_section(
    State(st): State<AppState>,
    Path(id): Path<String>,
    b: Body<SectionBody>,
) -> ApiResult<StatusCode> {
    st.core.rename_section(&id, &body(b)?.name).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_section(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    st.core.delete_section(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn retry_setup(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<(StatusCode, Json<WorkspaceDto>)> {
    let ws = st.core.retry_workspace_setup(&id).await?;
    Ok((StatusCode::ACCEPTED, Json(ws.into())))
}

pub async fn continue_workspace(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<ContinueResponse>> {
    let out = st.core.continue_workspace(&id).await?;
    Ok(Json(ContinueResponse {
        workspace: out.workspace.into(),
        previous_branch: out.previous_branch,
        warning: out.warning,
    }))
}

pub async fn archive_workspace(
    State(st): State<AppState>,
    Path(id): Path<String>,
    b: Result<Option<Json<ArchiveBody>>, JsonRejection>,
) -> ApiResult<Json<ArchiveResponse>> {
    // o corpo é opcional: sem ele, `force = false`
    let body = b?.map(|Json(b)| b).unwrap_or_default();
    let mut out = st
        .core
        .archive_workspace(&id, body.force.unwrap_or(false))
        .await?;
    if body.complete.unwrap_or(false) {
        out.workspace = st
            .core
            .set_workspace_status(&id, WorkspaceStatus::Done)
            .await?;
    }
    Ok(Json(ArchiveResponse {
        workspace: out.workspace.into(),
        warning: out.warning,
    }))
}

// ── catálogo do agente ──────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct CatalogQuery {
    #[serde(default)]
    refresh: bool,
}

pub async fn workspace_catalog(
    State(st): State<AppState>,
    Path(id): Path<String>,
    q: Result<Query<CatalogQuery>, QueryRejection>,
) -> ApiResult<Json<CatalogDto>> {
    Ok(Json(st.core.workspace_catalog(&id, q?.0.refresh).await?))
}

pub async fn add_mcp_server(
    State(st): State<AppState>,
    Path(id): Path<String>,
    b: Body<McpServerBody>,
) -> ApiResult<StatusCode> {
    st.core.add_mcp_server(&id, body(b)?).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct McpScopeQuery {
    scope: McpScopeDto,
}

pub async fn remove_mcp_server(
    State(st): State<AppState>,
    Path((id, name)): Path<(String, String)>,
    q: Result<Query<McpScopeQuery>, QueryRejection>,
) -> ApiResult<StatusCode> {
    st.core.remove_mcp_server(&id, &name, q?.0.scope).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ── sessões ─────────────────────────────────────────────────────────────────────────────

pub async fn list_sessions(
    State(st): State<AppState>,
    Path(workspace_id): Path<String>,
) -> ApiResult<Json<Vec<SessionDto>>> {
    st.core.get_workspace(&workspace_id).await?; // 404 se não existe
    let v = st.core.list_sessions(&workspace_id).await?;
    Ok(Json(session_views(&st.core, v).await?))
}

pub async fn create_session(
    State(st): State<AppState>,
    Path(workspace_id): Path<String>,
    b: Body<CreateSessionBody>,
) -> ApiResult<(StatusCode, Json<SessionDto>)> {
    let b = body(b)?;
    let s = st
        .core
        .create_session(NewSessionRequest {
            workspace_id,
            model: b.model,
            effort: b.effort,
            permission_mode: b.permission_mode,
            title: b.title,
        })
        .await?;
    Ok((StatusCode::CREATED, Json(session_view(&st.core, s).await?)))
}

pub async fn get_session(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<SessionDto>> {
    let s = st.core.get_session(&id).await?;
    Ok(Json(session_view(&st.core, s).await?))
}

pub async fn update_session(
    State(st): State<AppState>,
    Path(id): Path<String>,
    b: Body<SessionPatchBody>,
) -> ApiResult<Json<SessionDto>> {
    let b = body(b)?;
    let s = st
        .core
        .update_session(
            &id,
            SessionPatch {
                model: b.model,
                effort: b.effort,
                permission_mode: b.permission_mode,
                title: b.title,
            },
        )
        .await?;
    Ok(Json(session_view(&st.core, s).await?))
}

pub async fn send_message(
    State(st): State<AppState>,
    Path(id): Path<String>,
    b: Body<SendMessageBody>,
) -> ApiResult<StatusCode> {
    st.core.send_message(&id, &body(b)?.text).await?;
    Ok(StatusCode::ACCEPTED)
}

pub async fn cancel_session(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    st.core.cancel_session(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_session(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    st.core.delete_session(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn respond_permission(
    State(st): State<AppState>,
    Path((id, request_id)): Path<(String, String)>,
    b: Body<PermissionBody>,
) -> ApiResult<StatusCode> {
    let b = body(b)?;
    let decision = match (b.decision, b.answers) {
        (DecisionDto::Allow, None) => PermissionDecision::Allow,
        (DecisionDto::Allow, Some(answers)) => PermissionDecision::Answer { answers },
        (_, Some(_)) => {
            return Err(CoreError::Invalid("answers require the `allow` decision".into()).into());
        }
        (DecisionDto::Always, None) => PermissionDecision::AllowAlways,
        (DecisionDto::Deny, None) => PermissionDecision::Deny { message: b.message },
    };
    st.core
        .respond_permission(&id, &request_id, decision)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventsQuery {
    #[serde(default)]
    after_id: i64,
    limit: Option<u32>,
}

pub async fn list_events(
    State(st): State<AppState>,
    Path(id): Path<String>,
    q: Result<Query<EventsQuery>, QueryRejection>,
) -> ApiResult<Json<Vec<SessionEventDto>>> {
    let q = q?.0;
    st.core.get_session(&id).await?; // 404 se não existe
    let limit = q.limit.unwrap_or(EVENTS_DEFAULT).min(EVENTS_MAX);
    let v = st.core.list_session_events(&id, q.after_id, limit).await?;
    Ok(Json(v.into_iter().map(Into::into).collect()))
}

// ── worktree ────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct PathQuery {
    path: String,
}

pub async fn workspace_changes(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<ChangeDto>>> {
    Ok(Json(st.core.workspace_changes(&id).await?))
}

pub async fn workspace_diff(
    State(st): State<AppState>,
    Path(id): Path<String>,
    q: Result<Query<PathQuery>, QueryRejection>,
) -> ApiResult<Json<FileDiffDto>> {
    Ok(Json(st.core.workspace_diff(&id, &q?.0.path).await?))
}

pub async fn workspace_files(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<String>>> {
    Ok(Json(st.core.workspace_files(&id).await?))
}

pub async fn workspace_file(
    State(st): State<AppState>,
    Path(id): Path<String>,
    q: Result<Query<PathQuery>, QueryRejection>,
) -> ApiResult<Json<FileContentDto>> {
    Ok(Json(st.core.workspace_file(&id, &q?.0.path).await?))
}

pub async fn workspace_artifacts(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<ArtifactDto>>> {
    Ok(Json(st.core.workspace_artifacts(&id).await?))
}

pub async fn export_artifact(
    State(st): State<AppState>,
    Path(id): Path<String>,
    q: Result<Query<PathQuery>, QueryRejection>,
) -> ApiResult<Json<ExportedDto>> {
    Ok(Json(st.core.export_artifact(&id, &q?.0.path).await?))
}

pub async fn list_editors(State(st): State<AppState>) -> ApiResult<Json<Vec<EditorDto>>> {
    Ok(Json(st.core.editors().await?))
}

pub async fn open_workspace(
    State(st): State<AppState>,
    Path(id): Path<String>,
    b: Body<OpenWorkspaceBody>,
) -> ApiResult<StatusCode> {
    let b = body(b)?;
    st.core.open_workspace(&id, &b.editor).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ── terminais ───────────────────────────────────────────────────────────────────────────

fn terminal_view(t: &Terminal) -> TerminalDto {
    let exit = t.exit();
    TerminalDto {
        id: t.id.clone(),
        workspace_id: t.workspace_id.clone(),
        kind: t.kind.as_str(),
        name: t.name.clone(),
        running: exit.is_none(),
        exit_code: exit.flatten(),
    }
}

pub async fn setup_log(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<SetupLogDto>> {
    Ok(Json(SetupLogDto {
        log: st.core.setup_log(&id).await?,
    }))
}

pub async fn list_terminals(
    State(st): State<AppState>,
    Path(workspace_id): Path<String>,
) -> ApiResult<Json<Vec<TerminalDto>>> {
    st.core.get_workspace(&workspace_id).await?; // 404 se não existe
    let list = st.core.list_terminals(&workspace_id);
    Ok(Json(list.iter().map(|t| terminal_view(t)).collect()))
}

pub async fn create_terminal(
    State(st): State<AppState>,
    Path(workspace_id): Path<String>,
    b: Body<CreateTerminalBody>,
) -> ApiResult<(StatusCode, Json<TerminalDto>)> {
    let b = body(b)?;
    let kind = match b.kind.as_str() {
        "shell" => TerminalKind::Shell,
        "setup" => TerminalKind::Setup,
        "run" => TerminalKind::Run,
        "script" => TerminalKind::Script,
        other => return Err(CoreError::Invalid(format!("unknown terminal kind: {other}")).into()),
    };
    let terminal = st
        .core
        .create_terminal(NewTerminalRequest {
            workspace_id,
            kind,
            name: b.name,
            cols: b.cols.unwrap_or(80),
            rows: b.rows.unwrap_or(24),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(terminal_view(&terminal))))
}

pub async fn delete_terminal(State(st): State<AppState>, Path(id): Path<String>) -> StatusCode {
    st.core.remove_terminal(&id);
    StatusCode::NO_CONTENT
}

pub async fn stop_terminal(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    st.core.stop_terminal(&id)?;
    Ok(StatusCode::NO_CONTENT)
}

// ── pull requests ───────────────────────────────────────────────────────────────────────

pub async fn pull_request(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<PullRequestStatusDto>> {
    Ok(Json(st.core.pull_request_status(&id).await?))
}

pub async fn create_pull_request(
    State(st): State<AppState>,
    Path(id): Path<String>,
    b: Body<CreatePullRequestBody>,
) -> ApiResult<(StatusCode, Json<PullRequestStatusDto>)> {
    let b = body(b)?;
    let status = st
        .core
        .create_pull_request(
            &id,
            NewPullRequestRequest {
                title: b.title,
                body: b.body.unwrap_or_default(),
                draft: b.draft.unwrap_or(false),
            },
        )
        .await?;
    Ok((StatusCode::CREATED, Json(status)))
}

pub async fn push_pull_request(
    State(st): State<AppState>,
    Path(id): Path<String>,
    b: Body<PushBody>,
) -> ApiResult<Json<PullRequestStatusDto>> {
    let message = body(b)?.message;
    Ok(Json(st.core.push_pull_request(&id, &message).await?))
}

pub async fn merge_pull_request(
    State(st): State<AppState>,
    Path(id): Path<String>,
    b: Body<MergeBody>,
) -> ApiResult<Json<PullRequestStatusDto>> {
    let b = body(b)?;
    let method = match b.method.as_str() {
        "squash" => MergeMethod::Squash,
        "merge" => MergeMethod::Merge,
        "rebase" => MergeMethod::Rebase,
        other => return Err(CoreError::Invalid(format!("unknown merge method: {other}")).into()),
    };
    Ok(Json(
        st.core.merge_pull_request(&id, method, &b.head_oid).await?,
    ))
}
