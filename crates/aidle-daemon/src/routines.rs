// SPDX-License-Identifier: AGPL-3.0-or-later

//! Rotinas: um prompt com horário. Cada execução cria um workspace e uma sessão comuns, manda o
//! prompt e deixa a conversa para o usuário. Confirmar é responder no chat.
//!
//! O agendador compara o relógio de parede a cada poucos segundos, em vez de dormir até o
//! horário: uma espera longa não anda enquanto a máquina dorme. O que venceu nesse meio tempo
//! roda **uma vez** quando ela volta.

use std::path::PathBuf;
use std::time::Duration;

use aidle_store::{
    EventType, NewRoutineRun, PermissionMode, Repository, Routine, RoutineMode, RoutineRun,
    RoutineSpec, SessionState, WorkspaceState,
};
use chrono::{DateTime, Datelike, Local, NaiveDateTime, TimeZone};
use serde_json::Value;
use tokio::sync::broadcast::error::RecvError;
use tokio::task::JoinHandle;

use crate::bus::ServerEvent;
use crate::core::Core;
use crate::error::{CoreError, Result};
use crate::sessions::NewSessionRequest;
use crate::workspaces::NewWorkspaceRequest;

const TICK: Duration = Duration::from_secs(20);
/// Atraso a partir do qual a execução é marcada como atrasada.
const LATE_AFTER_MS: i64 = 5 * 60 * 1000;
/// Execuções devolvidas pela API.
const RUNS_LIMIT: u32 = 30;
/// Com isto no fim da resposta, e nada mudado, a execução é arquivada sozinha.
const NOTHING_TO_DO: &str = "[nothing-to-do]";
/// Pasta (em `data_dir`) do repositório vazio das rotinas sem repositório.
const SCRATCH_DIR: &str = "Routines";

const PROMPT_COMMON: &str = "This conversation is a scheduled run of an Aidle routine, and the \
    user may not be watching. Reply in the language of the routine's prompt. A reply ending in \
    [nothing-to-do] is archived without notifying the user. Use it only when the routine looks for \
    pending items and found none at all (no pull requests, no tasks, no changes). Never use it when \
    the prompt asks you to report, summarize or answer something, or when anything failed.";
const PROMPT_CONFIRM: &str = "Until the user replies approving, only read and gather information: \
    do not change files, commit, push, comment, publish or send anything. Finish by saying what \
    you propose to do and asking which items to go ahead with.";
const PROMPT_AUTO: &str = "Carry out the task without asking for confirmation, but do not push, \
    publish, comment or send anything unless the routine's prompt asks for it.";

/// Instruções que acompanham a sessão de uma rotina, em uma linha.
pub(crate) fn system_prompt(mode: RoutineMode) -> String {
    let rule = match mode {
        RoutineMode::Confirm => PROMPT_CONFIRM,
        RoutineMode::Auto => PROMPT_AUTO,
    };
    format!("{PROMPT_COMMON} {rule}")
}

/// O que o usuário preenche no formulário.
#[derive(Debug, Clone)]
pub struct RoutineInput {
    pub name: String,
    pub prompt: String,
    pub repository_id: Option<String>,
    /// `HH:MM`, na hora local.
    pub time: String,
    /// 0 = segunda ... 6 = domingo.
    pub days: Vec<u8>,
    pub mode: RoutineMode,
    pub model: Option<String>,
    pub enabled: bool,
    /// `None` mantém as regras que a rotina já tem.
    pub allowed_rules: Option<Vec<String>>,
}

fn parse_time(time: &str) -> Option<u32> {
    let (h, m) = time.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn local(naive: NaiveDateTime) -> Option<DateTime<Local>> {
    // No salto do horário de verão a hora não existe: roda uma hora depois.
    Local.from_local_datetime(&naive).earliest().or_else(|| {
        Local
            .from_local_datetime(&(naive + chrono::Duration::hours(1)))
            .earliest()
    })
}

/// O primeiro horário da rotina depois de `after` (epoch ms).
pub(crate) fn next_occurrence(after: i64, time_of_day: u32, days: u8) -> Option<i64> {
    let start = DateTime::from_timestamp_millis(after)?.with_timezone(&Local);
    (0..=7).find_map(|offset| {
        let date = start.date_naive() + chrono::Days::new(offset);
        if days & (1 << date.weekday().num_days_from_monday()) == 0 {
            return None;
        }
        let at = local(date.and_hms_opt(time_of_day / 60, time_of_day % 60, 0)?)?;
        (at.timestamp_millis() > after).then(|| at.timestamp_millis())
    })
}

fn now_ms() -> i64 {
    Local::now().timestamp_millis()
}

/// Nome de workspace a partir do nome da rotina e da hora: `prs-para-revisar-1207-0800`.
fn workspace_name(routine: &str, at: DateTime<Local>) -> String {
    let mut slug = String::new();
    for c in routine.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 32 {
            break;
        }
    }
    let slug = slug.trim_end_matches('-');
    let slug = if slug.is_empty() { "routine" } else { slug };
    format!("{slug}-{}", at.format("%m%d-%H%M"))
}

/// A regra no formato das configurações do Claude Code: `Tool` ou `Tool(conteúdo)`.
fn rules_from(suggestions: &Value) -> Vec<String> {
    suggestions
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["type"] == "addRules" && s["behavior"] == "allow")
        .flat_map(|s| s["rules"].as_array().into_iter().flatten())
        .filter_map(|r| {
            let tool = r["toolName"].as_str()?;
            Some(match r["ruleContent"].as_str() {
                Some(content) => format!("{tool}({content})"),
                None => tool.to_string(),
            })
        })
        .collect()
}

impl Core {
    pub async fn list_routines(&self) -> Result<Vec<(Routine, Option<RoutineRun>)>> {
        self.db(|s| {
            s.list_routines()?
                .into_iter()
                .map(|r| {
                    let last = s.list_routine_runs(&r.id, 1)?.pop();
                    Ok((r, last))
                })
                .collect()
        })
        .await
    }

    pub async fn list_routine_runs(&self, id: &str) -> Result<Vec<RoutineRun>> {
        let id = id.to_string();
        self.db(move |s| {
            s.get_routine(&id)?;
            s.list_routine_runs(&id, RUNS_LIMIT)
        })
        .await
    }

    pub async fn create_routine(&self, input: RoutineInput) -> Result<Routine> {
        let rules = input.allowed_rules.clone();
        let spec = self.routine_spec(input).await?;
        let mut routine = self.db(move |s| s.create_routine(spec)).await?;
        if let Some(rules) = rules {
            let id = routine.id.clone();
            routine = self.db(move |s| s.set_routine_rules(&id, &rules)).await?;
        }
        self.bus.publish(ServerEvent::RoutinesChanged);
        Ok(routine)
    }

    pub async fn update_routine(&self, id: &str, input: RoutineInput) -> Result<Routine> {
        let rules = input.allowed_rules.clone();
        let spec = self.routine_spec(input).await?;
        let rid = id.to_string();
        let routine = self
            .db(move |s| {
                s.get_routine(&rid)?;
                let routine = s.update_routine(&rid, spec)?;
                match rules {
                    Some(rules) => s.set_routine_rules(&rid, &rules),
                    None => Ok(routine),
                }
            })
            .await?;
        self.bus.publish(ServerEvent::RoutinesChanged);
        Ok(routine)
    }

    pub async fn delete_routine(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.db(move |s| s.delete_routine(&id)).await?;
        self.bus.publish(ServerEvent::RoutinesChanged);
        Ok(())
    }

    async fn routine_spec(&self, input: RoutineInput) -> Result<RoutineSpec> {
        let invalid = |m: &str| CoreError::Invalid(m.into());
        let name = input.name.trim().to_string();
        let prompt = input.prompt.trim().to_string();
        if name.is_empty() || prompt.is_empty() {
            return Err(invalid("a routine needs a name and a prompt"));
        }
        let time_of_day =
            parse_time(&input.time).ok_or_else(|| invalid("the time must be HH:MM"))?;
        if input.days.is_empty() || input.days.iter().any(|d| *d > 6) {
            return Err(invalid("choose at least one day of the week"));
        }
        let days = input.days.iter().fold(0u8, |bits, d| bits | (1 << d));
        let repository_id = input.repository_id.filter(|r| !r.is_empty());
        if let Some(rid) = &repository_id {
            self.get_repository(rid).await?;
        }
        Ok(RoutineSpec {
            name,
            prompt,
            repository_id,
            time_of_day,
            days,
            mode: input.mode,
            model: input.model.filter(|m| !m.trim().is_empty()),
            enabled: input.enabled,
            next_run_at: input
                .enabled
                .then(|| next_occurrence(now_ms(), time_of_day, days))
                .flatten(),
        })
    }

    /// Roda agora, a pedido do usuário. Não mexe no próximo horário.
    pub async fn run_routine(&self, id: &str) -> Result<RoutineRun> {
        let rid = id.to_string();
        let routine = self.db(move |s| s.get_routine(&rid)).await?;
        let run_id = self.start_run(&routine, false).await?;
        let rid = routine.id.clone();
        let runs = self.db(move |s| s.list_routine_runs(&rid, 5)).await?;
        runs.into_iter()
            .find(|r| r.id == run_id)
            .ok_or_else(|| CoreError::Internal("the run disappeared".into()))
    }

    /// Começa as rotinas vencidas em `now`. Devolve quantas começaram.
    pub async fn run_due_routines(&self, now: i64) -> Result<usize> {
        let routines = self.db(|s| s.list_routines()).await?;
        let mut started = 0;
        for routine in routines {
            let Some(due) = routine
                .next_run_at
                .filter(|at| routine.enabled && *at <= now)
            else {
                continue;
            };
            // O próximo horário é gravado antes: uma falha aqui não repete a cada volta.
            let next = next_occurrence(now, routine.time_of_day, routine.days);
            let rid = routine.id.clone();
            self.db(move |s| s.set_routine_next_run(&rid, next)).await?;
            match self.start_run(&routine, now - due > LATE_AFTER_MS).await {
                Ok(_) => started += 1,
                Err(e) => {
                    tracing::warn!(routine = %routine.name, "a rotina não rodou: {e}");
                    let new = NewRoutineRun {
                        routine_id: routine.id.clone(),
                        workspace_id: None,
                        late: false,
                        error: Some(e.to_string()),
                    };
                    self.db(move |s| s.create_routine_run(new)).await?;
                    self.bus.publish(ServerEvent::RoutinesChanged);
                }
            }
        }
        Ok(started)
    }

    /// Cria o workspace, registra a execução e segue em segundo plano.
    async fn start_run(&self, routine: &Routine, late: bool) -> Result<String> {
        // Uma de cada vez: duas chamadas juntas passariam pela checagem de sobreposição.
        let _guard = self.routine_start.lock().await;
        let rid = routine.id.clone();
        let last = self
            .db(move |s| s.list_routine_runs(&rid, RUNS_LIMIT))
            .await?;
        // As puladas não têm workspace: olha a última que de fato começou.
        if let Some(prev) = last.iter().find(|r| r.workspace_id.is_some())
            && still_working(prev)
        {
            return Err(CoreError::Conflict(
                "the previous run is still working or waiting for you".into(),
            ));
        }

        let repository_id = match &routine.repository_id {
            Some(id) => id.clone(),
            None => self.scratch_repository(SCRATCH_DIR).await?.id,
        };
        let base_name = workspace_name(&routine.name, Local::now());
        let mut name = base_name.clone();
        let mut attempt = 1;
        let mut rx = self.bus.subscribe();
        let ws = loop {
            let created = self
                .create_workspace(NewWorkspaceRequest {
                    repository_id: repository_id.clone(),
                    name: Some(name.clone()),
                    ..Default::default()
                })
                .await;
            match created {
                // nome ou branch repetidos (duas execuções no mesmo minuto)
                Err(CoreError::Conflict(_)) if attempt < 20 => {
                    attempt += 1;
                    name = format!("{base_name}-{attempt}");
                }
                other => break other?,
            }
        };

        let new = NewRoutineRun {
            routine_id: routine.id.clone(),
            workspace_id: Some(ws.id.clone()),
            late,
            error: None,
        };
        let run_id = self.db(move |s| s.create_routine_run(new)).await?;
        self.bus.publish(ServerEvent::RoutinesChanged);

        let (core, routine, run, ws_id) = (self.clone(), routine.clone(), run_id.clone(), ws.id);
        tokio::spawn(async move {
            // espera o worktree e o setup
            let state = loop {
                match core.get_workspace(&ws_id).await {
                    Ok(w) if w.state != WorkspaceState::Creating => break Ok(w),
                    Ok(_) => {}
                    Err(e) => break Err(e),
                }
                if let Err(RecvError::Closed) = rx.recv().await {
                    return;
                }
            };
            let result = match state {
                Ok(w) if w.state == WorkspaceState::Ready => {
                    core.converse(&routine, &run, &ws_id).await
                }
                Ok(w) => Err(CoreError::Conflict(
                    w.failure_reason
                        .unwrap_or_else(|| "the workspace was not created".into()),
                )),
                Err(e) => Err(e),
            };
            if let Err(e) = result {
                tracing::warn!(routine = %routine.name, "a execução falhou: {e}");
                let (id, message) = (run.clone(), e.to_string());
                let _ = core.db(move |s| s.fail_routine_run(&id, &message)).await;
            }
            core.bus.publish(ServerEvent::RoutinesChanged);
        });
        Ok(run_id)
    }

    /// Abre a sessão, manda o prompt e espera o primeiro turno.
    async fn converse(&self, routine: &Routine, run_id: &str, workspace_id: &str) -> Result<()> {
        let session = self
            .create_session(NewSessionRequest {
                workspace_id: workspace_id.into(),
                model: routine.model.clone(),
                effort: None,
                permission_mode: Some(match routine.mode {
                    RoutineMode::Confirm => PermissionMode::Ask,
                    RoutineMode::Auto => PermissionMode::Auto,
                }),
                title: Some(routine.name.clone()),
            })
            .await?;
        // Antes de enviar: é por este vínculo que o agente recebe as instruções e as regras.
        let (rid, sid) = (run_id.to_string(), session.id.clone());
        self.db(move |s| s.set_routine_run_session(&rid, &sid))
            .await?;
        let mut rx = self.bus.subscribe();
        self.send_message(&session.id, &routine.prompt).await?;
        self.bus.publish(ServerEvent::RoutinesChanged);

        // O turno pode esperar horas por uma permissão. Só um turno completo gera `usage`.
        loop {
            match rx.recv().await {
                Ok(ev) => match &*ev {
                    ServerEvent::SessionEvent(e) if e.session_id == session.id => {
                        match e.event_type {
                            EventType::Usage if e.payload["ok"] == true => break,
                            // falhou ou foi parado: fica para o usuário ver
                            EventType::Usage | EventType::Error | EventType::Status => {
                                return Ok(());
                            }
                            _ => {}
                        }
                    }
                    ServerEvent::SessionUpdated(s)
                        if s.id == session.id && s.state == SessionState::Archived =>
                    {
                        return Ok(());
                    }
                    ServerEvent::WorkspaceUpdated(w)
                        if w.id == workspace_id && w.state == WorkspaceState::Archived =>
                    {
                        return Ok(());
                    }
                    _ => {}
                },
                // Perdemos eventos: sem saber como o turno acabou, não arquiva.
                Err(_) => return Ok(()),
            }
        }
        self.archive_if_nothing_to_do(run_id, workspace_id, &session.id)
            .await
    }

    async fn archive_if_nothing_to_do(
        &self,
        run_id: &str,
        workspace_id: &str,
        session_id: &str,
    ) -> Result<()> {
        let events = self.list_session_events(session_id, 0, 2000).await?;
        let Some(reply) = events
            .iter()
            .rev()
            .find(|e| e.event_type == EventType::AssistantMessage)
            .and_then(|e| e.payload["text"].as_str())
            .and_then(|t| t.trim_end().strip_suffix(NOTHING_TO_DO))
            .map(|t| t.trim().to_string())
        else {
            return Ok(());
        };
        // O agente pode se enganar: com qualquer arquivo mudado, o workspace fica.
        if !self.workspace_changes(workspace_id).await?.is_empty() {
            return Ok(());
        }
        let ws = self.get_workspace(workspace_id).await?;
        let repo = self.get_repository(&ws.repository_id).await?;
        let rid = run_id.to_string();
        // A conversa some com o arquivamento: a resposta fica no histórico da rotina.
        self.db(move |s| s.set_routine_run_quiet(&rid, &reply))
            .await?;
        self.archive_workspace(workspace_id, false).await?;
        // Sem isto cada execução vazia deixaria uma branch para trás.
        if let Err(e) = self
            .git
            .delete_branch(&PathBuf::from(repo.path), &ws.branch, false)
            .await
        {
            tracing::debug!("não apaguei a branch {}: {e}", ws.branch);
        }
        Ok(())
    }

    /// Um repositório vazio em `data_dir`, para o que não é de projeto nenhum, criado no
    /// primeiro uso.
    pub(crate) async fn scratch_repository(&self, dir: &str) -> Result<Repository> {
        let path = self.config.data_dir.join(dir);
        self.git.init_empty_repo(&path).await?;
        let root = self.git.detect_repo(&path).await?.root;
        let key = root.to_string_lossy().into_owned();
        let find = |key: String| self.db(move |s| s.find_repository_by_path(&key));
        if let Some(repo) = find(key.clone()).await? {
            return Ok(repo);
        }
        match self.register_repository(&path).await {
            // outro pedido registrou no meio do caminho
            Err(CoreError::Conflict(m)) => find(key).await?.ok_or(CoreError::Conflict(m)),
            other => other,
        }
    }

    /// Nome da rotina que abriu a sessão, se foi uma rotina.
    pub(crate) async fn routine_name_of(&self, session_id: &str) -> Result<Option<String>> {
        let sid = session_id.to_string();
        let routine = self.db(move |s| s.routine_for_session(&sid)).await?;
        Ok(routine.map(|r| r.name))
    }

    /// "Permitir sempre" numa conversa de rotina vale também para as próximas execuções.
    pub(crate) async fn remember_routine_rules(
        &self,
        session_id: &str,
        request_id: &str,
    ) -> Result<()> {
        let sid = session_id.to_string();
        let Some(routine) = self.db(move |s| s.routine_for_session(&sid)).await? else {
            return Ok(());
        };
        let pending = self.pending_permissions(session_id).await?;
        let Some(request) = pending
            .iter()
            .find(|e| e.payload["requestId"] == request_id)
        else {
            return Ok(());
        };
        let mut rules = routine.allowed_rules.clone();
        for rule in rules_from(&request.payload["suggestions"]) {
            if !rules.contains(&rule) {
                rules.push(rule);
            }
        }
        if rules != routine.allowed_rules {
            self.db(move |s| s.set_routine_rules(&routine.id, &rules))
                .await?;
            self.bus.publish(ServerEvent::RoutinesChanged);
        }
        Ok(())
    }

    /// Partida do daemon: uma execução sem conversa não vai mais ganhar uma.
    pub async fn reconcile_routine_runs(&self) -> Result<usize> {
        self.db(|s| s.fail_unstarted_routine_runs("the daemon restarted before the run started"))
            .await
    }

    /// Começa o agendador. A tarefa vive até o processo sair.
    pub fn spawn_routine_scheduler(&self) -> JoinHandle<()> {
        let core = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(TICK).await;
                if let Err(e) = core.run_due_routines(now_ms()).await {
                    tracing::warn!("agendador de rotinas: {e}");
                }
            }
        })
    }
}

fn still_working(run: &RoutineRun) -> bool {
    if run.error.is_some() || run.workspace_state == Some(WorkspaceState::Archived) {
        return false;
    }
    match run.session_state {
        Some(s) => matches!(s, SessionState::Running | SessionState::WaitingForUser),
        // sem conversa: ainda preparando (ou ela foi excluída, com o workspace pronto)
        None => run.session_id.is_none() && run.workspace_state != Some(WorkspaceState::Failed),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> i64 {
        Local
            .with_ymd_and_hms(y, m, d, h, min, 0)
            .earliest()
            .unwrap()
            .timestamp_millis()
    }

    #[test]
    fn proximo_horario_respeita_os_dias() {
        const EVERY_DAY: u8 = 0b111_1111;
        const WEEKDAYS: u8 = 0b001_1111;
        let eight = 8 * 60;
        // 2026-12-07 é uma segunda
        assert_eq!(
            next_occurrence(at(2026, 12, 7, 7, 0), eight, EVERY_DAY),
            Some(at(2026, 12, 7, 8, 0))
        );
        // na hora exata já conta como passado
        assert_eq!(
            next_occurrence(at(2026, 12, 7, 8, 0), eight, EVERY_DAY),
            Some(at(2026, 12, 8, 8, 0))
        );
        // sexta à tarde pula para segunda
        assert_eq!(
            next_occurrence(at(2026, 12, 11, 9, 0), eight, WEEKDAYS),
            Some(at(2026, 12, 14, 8, 0))
        );
        // um dia só: a semana seguinte
        assert_eq!(
            next_occurrence(at(2026, 12, 7, 9, 0), eight, 1),
            Some(at(2026, 12, 14, 8, 0))
        );
    }

    #[test]
    fn nome_de_workspace_e_hora() {
        assert_eq!(parse_time("08:05"), Some(485));
        assert_eq!(parse_time("24:00"), None);
        assert_eq!(parse_time("8h"), None);
        let when = Local
            .with_ymd_and_hms(2026, 12, 7, 8, 0, 0)
            .earliest()
            .unwrap();
        assert_eq!(
            workspace_name("PRs para revisar!", when),
            "prs-para-revisar-1207-0800"
        );
        assert_eq!(workspace_name("✨", when), "routine-1207-0800");
    }

    #[test]
    fn so_guarda_regras_que_permitem() {
        let rules = rules_from(&json!([
            {"type":"addRules","behavior":"allow","rules":[
                {"toolName":"Bash","ruleContent":"gh pr list:*"},{"toolName":"WebSearch"}]},
            {"type":"addRules","behavior":"deny","rules":[{"toolName":"Edit"}]},
            {"type":"setMode","mode":"acceptEdits"}
        ]));
        assert_eq!(rules, ["Bash(gh pr list:*)", "WebSearch"]);
    }
}
