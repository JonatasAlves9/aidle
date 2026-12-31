// SPDX-License-Identifier: AGPL-3.0-or-later

//! Entidades persistidas. Serializam em camelCase, o formato que a API vai expor.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Enum que vira texto no banco e no JSON.
macro_rules! string_enum {
    ($(#[$m:meta])* $name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self.as_str()) }
        }
        impl FromStr for $name {
            type Err = String;
            fn from_str(s: &str) -> Result<Self, String> {
                match s {
                    $($text => Ok(Self::$variant),)+
                    other => Err(format!("unknown {}: {other:?}", stringify!($name))),
                }
            }
        }
        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(self.as_str())
            }
        }
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let s = String::deserialize(d)?;
                s.parse().map_err(serde::de::Error::custom)
            }
        }
    };
}

string_enum! {
    /// Coluna do quadro (sidebar). Escolhida pelo usuário.
    WorkspaceStatus {
        Backlog => "backlog",
        InProgress => "in_progress",
        Review => "review",
        Done => "done",
    }
}

string_enum! {
    /// `conductor` é a conversa geral que delega; fica fora das listas de trabalho.
    WorkspaceKind {
        Work => "work",
        Conductor => "conductor",
    }
}

string_enum! {
    /// Ciclo de vida do worktree: `creating → ready → archived`, ou `creating → failed`.
    WorkspaceState {
        Creating => "creating",
        Ready => "ready",
        Failed => "failed",
        Archived => "archived",
    }
}

string_enum! {
    /// Estado do agente: `idle ⇄ running`, `running → waiting_for_user`, `running → failed`.
    SessionState {
        Idle => "idle",
        Running => "running",
        WaitingForUser => "waiting_for_user",
        Failed => "failed",
        Archived => "archived",
    }
}

string_enum! {
    /// Se a rotina espera o usuário antes de agir.
    RoutineMode {
        Confirm => "confirm",
        Auto => "auto",
    }
}

string_enum! {
    /// Modo de permissão da sessão. O mapeamento para a CLI do agente é feito no adapter.
    PermissionMode {
        Ask => "ask",
        Plan => "plan",
        AcceptEdits => "accept-edits",
        Auto => "auto",
    }
}

string_enum! {
    /// Tipo do evento de sessão (log normalizado, independente do agente).
    EventType {
        UserMessage => "user_message",
        AssistantMessage => "assistant_message",
        ToolUse => "tool_use",
        ToolResult => "tool_result",
        PermissionRequest => "permission_request",
        PermissionResolved => "permission_resolved",
        Usage => "usage",
        Status => "status",
        Context => "context",
        Error => "error",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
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
    /// Scripts que o usuário dispara pelo nome, além de setup, run e archive.
    pub named_scripts: Vec<NamedScript>,
    pub created_at: i64,
}

/// Um script com nome. O nome o identifica na tela e no terminal que ele abre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedScript {
    pub name: String,
    pub command: String,
}

pub const MAX_NAMED_SCRIPTS: usize = 20;
pub const MAX_SCRIPT_NAME: usize = 40;

/// Confere e arruma a lista: nomes sem espaço nas pontas, de 1 a 40 caracteres, sem repetir
/// (maiúscula não conta), cada um com um comando. A mensagem de erro é para o usuário.
pub fn clean_named_scripts(
    scripts: Vec<NamedScript>,
) -> std::result::Result<Vec<NamedScript>, String> {
    if scripts.len() > MAX_NAMED_SCRIPTS {
        return Err(format!(
            "at most {MAX_NAMED_SCRIPTS} scripts per repository"
        ));
    }
    let mut out: Vec<NamedScript> = Vec::with_capacity(scripts.len());
    for s in scripts {
        let name = s.name.trim().to_string();
        if name.is_empty() {
            return Err("every script needs a name".into());
        }
        if name.chars().count() > MAX_SCRIPT_NAME || name.chars().any(char::is_control) {
            return Err(format!(
                "the script name \"{name}\" must be at most {MAX_SCRIPT_NAME} characters, on one line"
            ));
        }
        if s.command.trim().is_empty() {
            return Err(format!("the script \"{name}\" has no command"));
        }
        if out
            .iter()
            .any(|o| o.name.to_lowercase() == name.to_lowercase())
        {
            return Err(format!("two scripts are named \"{name}\""));
        }
        out.push(NamedScript {
            name,
            command: s.command,
        });
    }
    Ok(out)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewRepository {
    pub name: String,
    pub path: String,
    pub remote_url: Option<String>,
    /// Vazio usa `main`.
    pub default_branch: Option<String>,
    pub setup_script: Option<String>,
    pub run_script: Option<String>,
    pub archive_script: Option<String>,
    pub copy_files: Vec<String>,
}

/// Atualização parcial. `None` mantém o valor; nos campos anuláveis, `Some(None)` apaga.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepositoryPatch {
    pub name: Option<String>,
    pub remote_url: Option<Option<String>>,
    pub default_branch: Option<String>,
    pub setup_script: Option<Option<String>>,
    pub run_script: Option<Option<String>>,
    pub archive_script: Option<Option<String>>,
    pub copy_files: Option<Vec<String>>,
    pub memory: Option<bool>,
    pub named_scripts: Option<Vec<NamedScript>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub repository_id: String,
    pub kind: WorkspaceKind,
    /// Sessão do conductor que abriu o workspace, se foi uma.
    pub parent_session_id: Option<String>,
    pub name: String,
    /// Rótulo para mostrar no lugar do `name` (que é pasta e branch). Nasce da primeira mensagem
    /// quando o nome foi gerado automaticamente.
    pub title: Option<String>,
    pub branch: String,
    pub base_branch: String,
    pub path: String,
    pub status: WorkspaceStatus,
    /// Grupo da sidebar escolhido pelo usuário.
    pub section_id: Option<String>,
    pub state: WorkspaceState,
    pub port_base: Option<i64>,
    /// Passos da criação já concluídos (worktree, copy files, setup). A retomada começa daqui.
    pub setup_step: i64,
    pub failed_step: Option<String>,
    pub failure_reason: Option<String>,
    pub created_at: i64,
    pub archived_at: Option<i64>,
    /// O pull request atual do workspace.
    pub pull_request: Option<PullRequestLink>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestLink {
    pub number: i64,
    pub url: String,
    /// `open`, `merged` ou `closed`.
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewWorkspace {
    pub repository_id: String,
    pub name: String,
    pub branch: String,
    pub base_branch: String,
    pub path: String,
    pub port_base: Option<i64>,
    /// O nome foi gerado: o título sai da primeira mensagem.
    pub title_pending: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceFilter {
    pub repository_id: Option<String>,
    pub include_archived: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub workspace_id: String,
    pub agent: String,
    pub model: Option<String>,
    /// Esforço de raciocínio; `None` é o padrão do agente.
    pub effort: Option<String>,
    pub permission_mode: PermissionMode,
    /// Id do agente (`session_id` do Claude Code), usado em `--resume`.
    pub agent_session_id: Option<String>,
    pub title: Option<String>,
    pub state: SessionState,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSession {
    pub workspace_id: String,
    pub agent: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub permission_mode: PermissionMode,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionPatch {
    pub model: Option<Option<String>>,
    pub effort: Option<Option<String>>,
    pub permission_mode: Option<PermissionMode>,
    pub title: Option<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionEvent {
    /// Ordem global e crescente; é o `lastEventId` do WebSocket.
    pub id: i64,
    pub session_id: String,
    #[serde(rename = "type")]
    pub event_type: EventType,
    pub payload: serde_json::Value,
    pub created_at: i64,
}

/// O que uma sessão gastou, somado de todos os turnos.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMetrics {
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

/// Um workspace que saiu, com o que ficou registrado dele.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceHistory {
    pub workspace_id: String,
    pub repository_name: String,
    pub name: String,
    pub branch: String,
    pub base_branch: String,
    pub created_at: i64,
    pub finished_at: i64,
    /// Marcado como concluído (coluna Done), com ou sem PR mergeado.
    pub completed: bool,
    pub pull_requests: Vec<PullRequestLink>,
    pub sessions: Vec<SessionMetrics>,
}

/// Um prompt que roda num horário.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Routine {
    pub id: String,
    pub name: String,
    pub prompt: String,
    pub repository_id: Option<String>,
    /// Minutos desde a meia-noite, na hora local.
    pub time_of_day: u32,
    /// Bits dos dias da semana: 1 = segunda ... 64 = domingo.
    pub days: u8,
    pub mode: RoutineMode,
    pub model: Option<String>,
    pub enabled: bool,
    pub allowed_rules: Vec<String>,
    pub next_run_at: Option<i64>,
    pub created_at: i64,
}

/// O que o usuário escolhe ao criar ou editar uma rotina.
#[derive(Debug, Clone)]
pub struct RoutineSpec {
    pub name: String,
    pub prompt: String,
    pub repository_id: Option<String>,
    pub time_of_day: u32,
    pub days: u8,
    pub mode: RoutineMode,
    pub model: Option<String>,
    pub enabled: bool,
    pub next_run_at: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct NewRoutineRun {
    pub routine_id: String,
    pub workspace_id: Option<String>,
    pub late: bool,
    pub error: Option<String>,
}

/// Uma execução, com a situação atual do workspace e da sessão dela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineRun {
    pub id: String,
    pub routine_id: String,
    pub workspace_id: Option<String>,
    pub workspace_name: Option<String>,
    pub workspace_state: Option<WorkspaceState>,
    pub session_id: Option<String>,
    pub session_state: Option<SessionState>,
    pub started_at: i64,
    pub late: bool,
    pub quiet: bool,
    pub error: Option<String>,
    /// O que o agente disse numa execução arquivada por não ter o que fazer.
    pub reply: Option<String>,
}
