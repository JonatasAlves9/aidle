// SPDX-License-Identifier: AGPL-3.0-or-later

//! Formatos de entrada e saída da API. Os testes geram os tipos TypeScript correspondentes em
//! `ui/src/api/generated/` (ts-rs): ao mudar algo aqui, rode `cargo test` e versione o resultado.

use crate::catalog::LimitsDto;
use crate::characters::CharacterSummary;
use crate::repo_config::RepoConfig;
use std::collections::BTreeMap;

use aidle_store::{
    EventType, NamedScript, PermissionMode, PullRequestLink, Repository, Routine, RoutineMode,
    RoutineRun, SearchHit, Section, Session, SessionEvent, SessionMetrics, SessionState, Workspace,
    WorkspaceHistory, WorkspaceKind, WorkspaceState, WorkspaceStatus,
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::routines::RoutineInput;
use crate::workspaces::SETUP_STEPS;

/// Distingue campo ausente (`None`) de `null` explícito (`Some(None)`) num PATCH.
fn nullable<'de, T, D>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

// ── respostas ───────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RepositoryDto {
    pub id: String,
    pub name: String,
    pub path: String,
    pub remote_url: Option<String>,
    pub default_branch: String,
    pub setup_script: Option<String>,
    pub run_script: Option<String>,
    pub archive_script: Option<String>,
    pub copy_files: Vec<String>,
    /// Conversas novas recebem trechos de conversas antigas deste repositório.
    pub memory: bool,
    pub named_scripts: Vec<NamedScriptDto>,
    pub created_at: i64,
}

impl From<Repository> for RepositoryDto {
    fn from(r: Repository) -> Self {
        Self {
            id: r.id,
            name: r.name,
            path: r.path,
            remote_url: r.remote_url,
            default_branch: r.default_branch,
            setup_script: r.setup_script,
            run_script: r.run_script,
            archive_script: r.archive_script,
            copy_files: r.copy_files,
            memory: r.memory,
            named_scripts: r.named_scripts.into_iter().map(Into::into).collect(),
            created_at: r.created_at,
        }
    }
}

/// Um script com nome (ver `NamedScript`).
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct NamedScriptDto {
    pub name: String,
    pub command: String,
}

impl From<NamedScript> for NamedScriptDto {
    fn from(s: NamedScript) -> Self {
        Self {
            name: s.name,
            command: s.command,
        }
    }
}

impl From<NamedScriptDto> for NamedScript {
    fn from(s: NamedScriptDto) -> Self {
        Self {
            name: s.name,
            command: s.command,
        }
    }
}

/// A configuração que vale num workspace e o estado do `aidle.json` dele.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RepoConfigDto {
    pub file: Option<String>,
    pub trusted: bool,
    pub error: Option<String>,
    pub setup_script: Option<String>,
    pub run_script: Option<String>,
    /// Os scripts com nome em vigor (os do banco, ou os do `aidle.json` aprovado).
    pub named_scripts: Vec<NamedScriptDto>,
}

impl From<RepoConfig> for RepoConfigDto {
    fn from(c: RepoConfig) -> Self {
        Self {
            file: c.file,
            trusted: c.trusted,
            error: c.error,
            setup_script: c.repository.setup_script,
            run_script: c.repository.run_script,
            named_scripts: c
                .repository
                .named_scripts
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct TrustConfigBody {
    /// O conteúdo que o usuário revisou.
    pub content: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SectionDto {
    pub id: String,
    pub name: String,
}

impl From<Section> for SectionDto {
    fn from(s: Section) -> Self {
        Self {
            id: s.id,
            name: s.name,
        }
    }
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SectionBody {
    pub name: String,
}

/// Progresso da criação do workspace.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SetupDto {
    pub steps: Vec<String>,
    /// Quantos passos já terminaram.
    pub done: i64,
    pub failed_step: Option<String>,
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PullRequestLinkDto {
    pub number: i64,
    pub url: String,
    #[ts(type = "\"open\" | \"merged\" | \"closed\"")]
    pub state: String,
}

impl From<PullRequestLink> for PullRequestLinkDto {
    fn from(p: PullRequestLink) -> Self {
        Self {
            number: p.number,
            url: p.url,
            state: p.state,
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SessionMetricsDto {
    pub session_id: String,
    pub title: Option<String>,
    pub model: Option<String>,
    pub created_at: i64,
    pub turns: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    pub cost_usd: f64,
}

impl From<SessionMetrics> for SessionMetricsDto {
    fn from(m: SessionMetrics) -> Self {
        Self {
            session_id: m.session_id,
            title: m.title,
            model: m.model,
            created_at: m.created_at,
            turns: m.turns,
            input_tokens: m.input_tokens,
            output_tokens: m.output_tokens,
            cache_read_tokens: m.cache_read_tokens,
            cache_creation_tokens: m.cache_creation_tokens,
            cost_usd: m.cost_usd,
        }
    }
}

/// Uma mensagem de conversa que casou com a busca. O `snippet` marca o que casou entre
/// `\u0001` e `\u0002`.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SearchHitDto {
    pub event_id: i64,
    pub session_id: String,
    pub workspace_id: String,
    pub repository_name: String,
    pub workspace_name: String,
    pub workspace_title: Option<String>,
    pub session_title: Option<String>,
    pub from_user: bool,
    pub snippet: String,
    pub created_at: i64,
    /// O workspace já foi arquivado: a conversa só existe no histórico.
    pub archived: bool,
}

impl From<SearchHit> for SearchHitDto {
    fn from(h: SearchHit) -> Self {
        Self {
            event_id: h.event_id,
            session_id: h.session_id,
            workspace_id: h.workspace_id,
            repository_name: h.repository_name,
            workspace_name: h.workspace_name,
            workspace_title: h.workspace_title,
            session_title: h.session_title,
            from_user: h.from_user,
            snippet: h.snippet,
            created_at: h.created_at,
            archived: h.archived,
        }
    }
}

/// Um workspace finalizado ou arquivado, com as métricas que ficaram.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkspaceHistoryDto {
    pub workspace_id: String,
    pub repository_name: String,
    pub name: String,
    pub branch: String,
    pub base_branch: String,
    pub created_at: i64,
    pub finished_at: i64,
    pub completed: bool,
    pub pull_requests: Vec<PullRequestLinkDto>,
    pub sessions: Vec<SessionMetricsDto>,
}

impl From<WorkspaceHistory> for WorkspaceHistoryDto {
    fn from(h: WorkspaceHistory) -> Self {
        Self {
            workspace_id: h.workspace_id,
            repository_name: h.repository_name,
            name: h.name,
            branch: h.branch,
            base_branch: h.base_branch,
            created_at: h.created_at,
            finished_at: h.finished_at,
            completed: h.completed,
            pull_requests: h.pull_requests.into_iter().map(Into::into).collect(),
            sessions: h.sessions.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkspaceDto {
    pub id: String,
    pub repository_id: String,
    /// `conductor` é a conversa geral que delega: fica fora das listas de trabalho.
    #[ts(type = "\"work\" | \"conductor\"")]
    pub kind: WorkspaceKind,
    /// A sessão do conductor que abriu este workspace; `null` se foi você.
    pub parent_session_id: Option<String>,
    pub name: String,
    /// Rótulo para mostrar no lugar do `name`; vem da primeira mensagem de um workspace sem nome.
    pub title: Option<String>,
    pub branch: String,
    pub base_branch: String,
    pub path: String,
    #[ts(type = "\"backlog\" | \"in_progress\" | \"review\" | \"done\"")]
    pub status: WorkspaceStatus,
    pub section_id: Option<String>,
    #[ts(type = "\"creating\" | \"ready\" | \"failed\" | \"archived\"")]
    pub state: WorkspaceState,
    /// Início da faixa de portas do workspace (`PORT` nos scripts).
    pub port_base: Option<i64>,
    pub setup: SetupDto,
    pub pull_request: Option<PullRequestLinkDto>,
    pub created_at: i64,
    pub archived_at: Option<i64>,
}

impl From<Workspace> for WorkspaceDto {
    fn from(w: Workspace) -> Self {
        Self {
            id: w.id,
            repository_id: w.repository_id,
            kind: w.kind,
            parent_session_id: w.parent_session_id,
            name: w.name,
            title: w.title,
            branch: w.branch,
            base_branch: w.base_branch,
            path: w.path,
            status: w.status,
            section_id: w.section_id,
            state: w.state,
            port_base: w.port_base,
            setup: SetupDto {
                steps: SETUP_STEPS.map(String::from).to_vec(),
                done: w.setup_step,
                failed_step: w.failed_step,
                failure_reason: w.failure_reason,
            },
            pull_request: w.pull_request.map(Into::into),
            created_at: w.created_at,
            archived_at: w.archived_at,
        }
    }
}

/// `POST /conductor`: o workspace e a conversa única do conductor.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConductorResponse {
    /// Como o conductor se apresenta; a UI não conhece o nome de outro jeito.
    pub name: String,
    pub workspace: WorkspaceDto,
    pub session: SessionDto,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SessionEventDto {
    /// Ordem global e crescente: o `lastEventId` do WebSocket.
    pub id: i64,
    pub session_id: String,
    #[serde(rename = "type")]
    #[ts(
        type = "\"user_message\" | \"assistant_message\" | \"tool_use\" | \"tool_result\" | \"permission_request\" | \"permission_resolved\" | \"usage\" | \"status\" | \"context\" | \"error\""
    )]
    pub event_type: EventType,
    pub payload: Value,
    pub created_at: i64,
}

impl From<SessionEvent> for SessionEventDto {
    fn from(e: SessionEvent) -> Self {
        Self {
            id: e.id,
            session_id: e.session_id,
            event_type: e.event_type,
            payload: e.payload,
            created_at: e.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SessionDto {
    pub id: String,
    pub workspace_id: String,
    pub agent: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    #[ts(type = "\"ask\" | \"plan\" | \"accept-edits\" | \"auto\"")]
    pub permission_mode: PermissionMode,
    pub title: Option<String>,
    #[ts(type = "\"idle\" | \"running\" | \"waiting_for_user\" | \"failed\" | \"archived\"")]
    pub state: SessionState,
    /// Custo acumulado, em USD.
    pub cost_usd: f64,
    /// Eventos `permission_request` ainda sem resposta.
    pub pending_permissions: Vec<SessionEventDto>,
    pub created_at: i64,
    pub updated_at: i64,
    /// Nome da rotina que abriu a conversa.
    pub routine: Option<String>,
}

impl SessionDto {
    pub fn new(
        s: Session,
        cost_usd: f64,
        pending: Vec<SessionEvent>,
        routine: Option<String>,
    ) -> Self {
        Self {
            routine,
            id: s.id,
            workspace_id: s.workspace_id,
            agent: s.agent,
            model: s.model,
            effort: s.effort,
            permission_mode: s.permission_mode,
            title: s.title,
            state: s.state,
            cost_usd,
            pending_permissions: pending.into_iter().map(Into::into).collect(),
            created_at: s.created_at,
            updated_at: s.updated_at,
        }
    }
}

/// Estado inicial da UI numa chamada só.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SnapshotDto {
    pub last_event_id: i64,
    pub repositories: Vec<RepositoryDto>,
    pub sections: Vec<SectionDto>,
    pub workspaces: Vec<WorkspaceDto>,
    pub sessions: Vec<SessionDto>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ArchiveResponse {
    pub workspace: WorkspaceDto,
    /// O script de archive falhou; o workspace foi arquivado mesmo assim.
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContinueResponse {
    pub workspace: WorkspaceDto,
    pub previous_branch: String,
    /// Algo ficou na branch antiga.
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ErrorDetail {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

/// Mensagens que o daemon envia pelo WebSocket.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum ServerMessage {
    /// Primeira mensagem de toda conexão.
    #[serde(rename = "hello", rename_all = "camelCase")]
    Hello { last_event_id: i64 },
    #[serde(rename = "workspace.updated")]
    WorkspaceUpdated { workspace: WorkspaceDto },
    #[serde(rename = "session.updated")]
    SessionUpdated { session: SessionDto },
    #[serde(rename = "session.event")]
    SessionEvent { event: SessionEventDto },
    /// Texto parcial; não é gravado nem tem id.
    #[serde(rename = "session.delta", rename_all = "camelCase")]
    SessionDelta { session_id: String, text: String },
    /// Uso no meio de um turno; não é gravado.
    #[serde(rename = "session.usage", rename_all = "camelCase")]
    SessionUsage {
        session_id: String,
        #[ts(type = "number | null")]
        context_tokens: Option<u64>,
        #[ts(type = "number | null")]
        context_window: Option<u64>,
        limits: Option<LimitsDto>,
    },
    /// O cliente ficou para trás: refaça o snapshot por REST.
    #[serde(rename = "resync")]
    Resync,
    #[serde(rename = "routines.changed")]
    RoutinesChanged,
    #[serde(rename = "sections.changed")]
    SectionsChanged { sections: Vec<SectionDto> },
    #[serde(rename = "characters.changed")]
    CharactersChanged,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CharacterSummaryDto {
    pub id: String,
    pub name: String,
    /// `[largura, altura]` em pixels.
    pub size: [u32; 2],
    pub builtin: bool,
    pub active: bool,
}

impl From<CharacterSummary> for CharacterSummaryDto {
    fn from(c: CharacterSummary) -> Self {
        Self {
            id: c.id,
            name: c.name,
            size: c.size,
            builtin: c.builtin,
            active: c.active,
        }
    }
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ActiveCharacterBody {
    pub id: String,
}

// ── pedidos ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct RegisterRepositoryBody {
    pub path: String,
}

/// Campos ausentes não mudam; `null` apaga os scripts.
#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
#[ts(export, optional_fields)]
pub struct RepositoryPatchBody {
    pub name: Option<String>,
    pub default_branch: Option<String>,
    #[serde(deserialize_with = "nullable")]
    #[ts(optional, type = "string | null")]
    pub setup_script: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    #[ts(optional, type = "string | null")]
    pub run_script: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    #[ts(optional, type = "string | null")]
    pub archive_script: Option<Option<String>>,
    pub copy_files: Option<Vec<String>>,
    pub memory: Option<bool>,
    pub named_scripts: Option<Vec<NamedScriptDto>>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, optional_fields)]
pub struct CreateWorkspaceBody {
    pub repository_id: String,
    pub name: Option<String>,
    pub base_branch: Option<String>,
    pub branch: Option<String>,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
#[ts(export, optional_fields)]
pub struct WorkspacePatchBody {
    #[ts(
        optional,
        type = "\"backlog\" | \"in_progress\" | \"review\" | \"done\""
    )]
    pub status: Option<WorkspaceStatus>,
    /// `null` tira o workspace da seção.
    #[serde(deserialize_with = "nullable")]
    #[ts(optional, type = "string | null")]
    pub section_id: Option<Option<String>>,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(deny_unknown_fields, default)]
#[ts(export, optional_fields)]
pub struct ArchiveBody {
    /// Descarta alterações não commitadas.
    pub force: Option<bool>,
    /// Marca como concluído (coluna Done) ao arquivar, mesmo sem PR mergeado.
    pub complete: Option<bool>,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
#[ts(export, optional_fields)]
pub struct CreateSessionBody {
    pub model: Option<String>,
    /// `low`, `medium`, `high`, `xhigh` ou `max`.
    pub effort: Option<String>,
    #[ts(optional, type = "\"ask\" | \"plan\" | \"accept-edits\" | \"auto\"")]
    pub permission_mode: Option<PermissionMode>,
    pub title: Option<String>,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
#[ts(export, optional_fields)]
pub struct SessionPatchBody {
    #[serde(deserialize_with = "nullable")]
    #[ts(optional, type = "string | null")]
    pub model: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    #[ts(optional, type = "string | null")]
    pub effort: Option<Option<String>>,
    #[ts(optional, type = "\"ask\" | \"plan\" | \"accept-edits\" | \"auto\"")]
    pub permission_mode: Option<PermissionMode>,
    #[serde(deserialize_with = "nullable")]
    #[ts(optional, type = "string | null")]
    pub title: Option<Option<String>>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SendMessageBody {
    pub text: String,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum DecisionDto {
    Allow,
    Deny,
    /// Permitir e aplicar a regra sugerida pelo agente (vale para a sessão).
    Always,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, optional_fields)]
pub struct PermissionBody {
    pub decision: DecisionDto,
    /// Motivo enviado ao agente quando `deny`.
    pub message: Option<String>,
    /// Respostas a um `AskUserQuestion` (com `allow`): texto da pergunta → resposta.
    pub answers: Option<BTreeMap<String, String>>,
}

// ── terminais ───────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TerminalDto {
    pub id: String,
    pub workspace_id: String,
    #[ts(type = "\"shell\" | \"setup\" | \"run\" | \"script\"")]
    pub kind: &'static str,
    /// O nome do script, em `script`.
    pub name: Option<String>,
    pub running: bool,
    pub exit_code: Option<u32>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, optional_fields)]
pub struct CreateTerminalBody {
    #[ts(type = "\"shell\" | \"setup\" | \"run\" | \"script\"")]
    pub kind: String,
    /// Obrigatório em `script`: o nome do script a rodar.
    pub name: Option<String>,
    pub cols: Option<u16>,
    pub rows: Option<u16>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SetupLogDto {
    /// Saída do setup rodado na criação; `null` se não houve.
    pub log: Option<String>,
}

/// O que o navegador manda pelo WebSocket de um terminal. A saída volta em quadros binários,
/// e o fim do processo como texto `{"type":"exit","code":0}`.
#[derive(Debug, Deserialize, TS)]
#[serde(tag = "type", rename_all = "lowercase")]
#[ts(export)]
pub enum TerminalInput {
    Input { data: String },
    Resize { cols: u16, rows: u16 },
}

// ── pull requests ───────────────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, optional_fields)]
pub struct CreatePullRequestBody {
    /// Título do PR, e mensagem do commit se houver algo não commitado.
    pub title: String,
    pub body: Option<String>,
    pub draft: Option<bool>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PushBody {
    /// Mensagem do commit das alterações pendentes.
    pub message: String,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct MergeBody {
    #[ts(type = "\"squash\" | \"merge\" | \"rebase\"")]
    pub method: String,
    /// O último commit que a pessoa viu: se o PR andou, o merge não acontece.
    pub head_oid: String,
}

// ── rotinas ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RoutineRunDto {
    pub id: String,
    pub started_at: i64,
    /// Rodou depois do horário, porque a máquina estava desligada ou dormindo.
    pub late: bool,
    /// `nothing`: não havia o que fazer, e o workspace foi arquivado.
    #[ts(type = "\"running\" | \"waiting\" | \"done\" | \"nothing\" | \"failed\"")]
    pub status: &'static str,
    pub error: Option<String>,
    /// A resposta de uma execução arquivada (`nothing`).
    pub reply: Option<String>,
    pub workspace_id: Option<String>,
    pub workspace_name: Option<String>,
    /// O workspace foi arquivado: não há mais conversa para abrir.
    pub archived: bool,
}

impl From<RoutineRun> for RoutineRunDto {
    fn from(r: RoutineRun) -> Self {
        let archived = r.workspace_state == Some(WorkspaceState::Archived);
        let status = if r.error.is_some()
            || r.workspace_state == Some(WorkspaceState::Failed)
            || r.session_state == Some(SessionState::Failed)
        {
            "failed"
        } else if r.quiet {
            "nothing"
        } else if archived {
            "done"
        } else {
            match r.session_state {
                Some(SessionState::Running) => "running",
                Some(SessionState::WaitingForUser) => "waiting",
                None if r.session_id.is_none() => "running",
                _ => "done",
            }
        };
        Self {
            id: r.id,
            started_at: r.started_at,
            late: r.late,
            status,
            error: r.error,
            reply: r.reply,
            workspace_id: r.workspace_id,
            workspace_name: r.workspace_name,
            archived,
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RoutineDto {
    pub id: String,
    pub name: String,
    pub prompt: String,
    pub repository_id: Option<String>,
    /// `HH:MM`, na hora local.
    pub time: String,
    /// 0 = segunda ... 6 = domingo.
    pub days: Vec<u8>,
    #[ts(type = "\"confirm\" | \"auto\"")]
    pub mode: RoutineMode,
    pub model: Option<String>,
    pub enabled: bool,
    /// O que o usuário já mandou permitir sempre.
    pub allowed_rules: Vec<String>,
    pub next_run_at: Option<i64>,
    pub last_run: Option<RoutineRunDto>,
}

impl RoutineDto {
    pub fn new(r: Routine, last: Option<RoutineRun>) -> Self {
        Self {
            id: r.id,
            name: r.name,
            prompt: r.prompt,
            repository_id: r.repository_id,
            time: format!("{:02}:{:02}", r.time_of_day / 60, r.time_of_day % 60),
            days: (0..7).filter(|d| r.days & (1 << d) != 0).collect(),
            mode: r.mode,
            model: r.model,
            enabled: r.enabled,
            allowed_rules: r.allowed_rules,
            next_run_at: r.next_run_at,
            last_run: last.map(Into::into),
        }
    }
}

/// Criar e editar mandam o formulário inteiro.
#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, optional_fields)]
pub struct RoutineBody {
    pub name: String,
    pub prompt: String,
    pub repository_id: Option<String>,
    pub time: String,
    pub days: Vec<u8>,
    #[ts(type = "\"confirm\" | \"auto\"")]
    pub mode: RoutineMode,
    pub model: Option<String>,
    pub enabled: bool,
    /// Ausente mantém as regras atuais.
    pub allowed_rules: Option<Vec<String>>,
}

impl From<RoutineBody> for RoutineInput {
    fn from(b: RoutineBody) -> Self {
        Self {
            name: b.name,
            prompt: b.prompt,
            repository_id: b.repository_id,
            time: b.time,
            days: b.days,
            mode: b.mode,
            model: b.model,
            enabled: b.enabled,
            allowed_rules: b.allowed_rules,
        }
    }
}
