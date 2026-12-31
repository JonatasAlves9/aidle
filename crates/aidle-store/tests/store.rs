// SPDX-License-Identifier: AGPL-3.0-or-later
use aidle_store::*;
use serde_json::json;

fn repo(store: &Store, name: &str) -> Repository {
    store
        .create_repository(NewRepository {
            name: name.into(),
            path: format!("/tmp/{name}"),
            copy_files: vec![".env".into()],
            ..Default::default()
        })
        .unwrap()
}

fn workspace(store: &Store, repo: &Repository, name: &str) -> Workspace {
    store
        .create_workspace(NewWorkspace {
            repository_id: repo.id.clone(),
            name: name.into(),
            branch: format!("aidle/{name}"),
            base_branch: "main".into(),
            path: format!("{}/ws/{name}", repo.path),
            port_base: None,
            title_pending: false,
        })
        .unwrap()
}

fn session(store: &Store, ws: &Workspace) -> Session {
    store
        .create_session(NewSession {
            effort: None,
            workspace_id: ws.id.clone(),
            agent: "claude-code".into(),
            model: None,
            permission_mode: PermissionMode::Ask,
            title: None,
        })
        .unwrap()
}

#[test]
fn migracoes_sao_idempotentes_e_persistem_em_arquivo() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("aidle.db");
    let id = {
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), LATEST_VERSION);
        repo(&store, "billing").id
    };
    // Reabrir não reaplica nada e mantém os dados.
    let store = Store::open(&path).unwrap();
    assert_eq!(store.schema_version().unwrap(), LATEST_VERSION);
    assert_eq!(store.get_repository(&id).unwrap().name, "billing");
}

#[test]
fn recusa_banco_de_versao_mais_nova() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("aidle.db");
    Store::open(&path).unwrap();
    let conn = rusqlite_conn(&path);
    conn.pragma_update(None, "user_version", LATEST_VERSION + 1)
        .unwrap();
    drop(conn);
    match Store::open(&path) {
        Err(StoreError::SchemaTooNew { found, supported }) => {
            assert_eq!((found, supported), (LATEST_VERSION + 1, LATEST_VERSION));
        }
        other => panic!("esperava SchemaTooNew, veio {:?}", other.map(|_| ())),
    }
}

// O crate `rusqlite` não é reexportado de propósito; os testes abrem o arquivo por conta própria.
fn rusqlite_conn(path: &std::path::Path) -> rusqlite::Connection {
    rusqlite::Connection::open(path).unwrap()
}

#[test]
fn repositorio_crud_e_unicidade() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "billing");
    assert_eq!(r.default_branch, "main");
    assert_eq!(r.copy_files, vec![".env"]);

    assert!(matches!(
        store.create_repository(NewRepository {
            name: "outro".into(),
            path: r.path.clone(),
            ..Default::default()
        }),
        Err(StoreError::Conflict(_))
    ));
    assert_eq!(
        store.find_repository_by_path(&r.path).unwrap().unwrap().id,
        r.id
    );

    let up = store
        .update_repository(
            &r.id,
            RepositoryPatch {
                setup_script: Some(Some("pnpm install".into())),
                copy_files: Some(vec![]),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(up.setup_script.as_deref(), Some("pnpm install"));
    assert!(up.copy_files.is_empty());
    // Some(None) apaga; None mantém.
    let up = store
        .update_repository(
            &r.id,
            RepositoryPatch {
                setup_script: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(up.setup_script, None);
    assert_eq!(up.name, "billing");

    assert!(matches!(
        store.get_repository("nao-existe"),
        Err(StoreError::NotFound { .. })
    ));
}

#[test]
fn repositorio_so_com_arquivados_some_e_volta_pelo_caminho() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "billing");
    let w = workspace(&store, &r, "lisbon");
    store.archive_workspace(&w.id).unwrap();

    store.delete_repository(&r.id).unwrap();
    assert!(store.list_repositories().unwrap().is_empty());
    assert!(store.find_repository_by_path(&r.path).unwrap().is_none());
    assert!(matches!(
        store.get_repository(&r.id),
        Err(StoreError::NotFound { .. })
    ));
    assert_eq!(store.workspace_history().unwrap().len(), 1);

    let back = store.restore_repository(&r.path).unwrap().unwrap();
    assert_eq!(back.id, r.id);
    assert_eq!(store.list_repositories().unwrap().len(), 1);
}

#[test]
fn nao_remove_repositorio_com_workspaces() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "billing");
    workspace(&store, &r, "lisbon");
    assert!(matches!(
        store.delete_repository(&r.id),
        Err(StoreError::Constraint(_))
    ));
    let vazio = repo(&store, "vazio");
    store.delete_repository(&vazio.id).unwrap();
    assert!(matches!(
        store.delete_repository(&vazio.id),
        Err(StoreError::NotFound { .. })
    ));
}

#[test]
fn workspace_nome_unico_por_repositorio() {
    let store = Store::open_in_memory().unwrap();
    let a = repo(&store, "a");
    let b = repo(&store, "b");
    workspace(&store, &a, "lisbon");
    workspace(&store, &b, "lisbon"); // em outro repositório pode
    let dup = store.create_workspace(NewWorkspace {
        repository_id: a.id.clone(),
        name: "lisbon".into(),
        branch: "aidle/outra".into(),
        base_branch: "main".into(),
        path: "/tmp/outro".into(),
        port_base: None,
        title_pending: false,
    });
    assert!(matches!(dup, Err(StoreError::Conflict(_))));
}

#[test]
fn workspace_maquina_de_estados_e_retomada() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "a");
    let w = workspace(&store, &r, "tallinn");
    assert_eq!(
        (w.state, w.status, w.setup_step),
        (WorkspaceState::Creating, WorkspaceStatus::InProgress, 0)
    );

    store.mark_workspace_step(&w.id, 1).unwrap();
    let w = store
        .mark_workspace_failed(&w.id, "setup", "exit 1")
        .unwrap();
    assert_eq!(w.state, WorkspaceState::Failed);
    assert_eq!(w.setup_step, 1);
    assert_eq!(w.failed_step.as_deref(), Some("setup"));
    assert_eq!(w.failure_reason.as_deref(), Some("exit 1"));

    // Retomar mantém o passo e limpa a falha.
    let w = store.mark_workspace_retrying(&w.id).unwrap();
    assert_eq!(
        (w.state, w.setup_step, w.failed_step.clone()),
        (WorkspaceState::Creating, 1, None)
    );
    let w = store.mark_workspace_ready(&w.id, 3).unwrap();
    assert_eq!((w.state, w.setup_step), (WorkspaceState::Ready, 3));

    // Transição inválida (ready -> failed) não acha a linha na condição e vira NotFound.
    assert!(store.mark_workspace_failed(&w.id, "x", "y").is_err());

    let w = store
        .set_workspace_status(&w.id, WorkspaceStatus::Review)
        .unwrap();
    assert_eq!(w.status, WorkspaceStatus::Review);
}

#[test]
fn arquivar_workspace_arquiva_sessoes_e_some_da_lista() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "a");
    let w1 = workspace(&store, &r, "um");
    let w2 = workspace(&store, &r, "dois");
    let s = session(&store, &w1);

    let w1 = store.archive_workspace(&w1.id).unwrap();
    assert_eq!(w1.state, WorkspaceState::Archived);
    assert!(w1.archived_at.is_some());
    assert_eq!(
        store.get_session(&s.id).unwrap().state,
        SessionState::Archived
    );
    // arquivada é terminal, e sessão inexistente continua sendo erro
    let depois = store.set_session_state(&s.id, SessionState::Idle).unwrap();
    assert_eq!(depois.state, SessionState::Archived);
    assert!(matches!(
        store.set_session_state("nada", SessionState::Idle),
        Err(StoreError::NotFound { .. })
    ));

    let ativos = store.list_workspaces(&WorkspaceFilter::default()).unwrap();
    assert_eq!(
        ativos.iter().map(|w| &w.id).collect::<Vec<_>>(),
        vec![&w2.id]
    );
    let todos = store
        .list_workspaces(&WorkspaceFilter {
            include_archived: true,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(todos.len(), 2);
    // Arquivar de novo é inofensivo.
    assert_eq!(
        store.archive_workspace(&w1.id).unwrap().archived_at,
        w1.archived_at
    );
}

#[test]
fn varias_sessoes_por_workspace_e_patch() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "a");
    let w = workspace(&store, &r, "um");
    let s1 = session(&store, &w);
    let s2 = session(&store, &w);
    assert_eq!(store.list_sessions(&w.id).unwrap().len(), 2);

    let up = store
        .update_session(
            &s1.id,
            SessionPatch {
                effort: Some(Some("high".into())),
                model: Some(Some("opus".into())),
                permission_mode: Some(PermissionMode::Auto),
                title: Some(Some("Refactor".into())),
            },
        )
        .unwrap();
    assert_eq!(up.permission_mode, PermissionMode::Auto);
    assert_eq!(
        store.get_session(&s2.id).unwrap().permission_mode,
        PermissionMode::Ask
    );

    let s = store.set_agent_session_id(&s1.id, "abc-123").unwrap();
    assert_eq!(s.agent_session_id.as_deref(), Some("abc-123"));
}

#[test]
fn eventos_sao_ordenados_paginados_e_append_only() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "a");
    let w = workspace(&store, &r, "um");
    let s1 = session(&store, &w);
    let s2 = session(&store, &w);

    let e1 = store
        .append_event(&s1.id, EventType::UserMessage, &json!({"text": "oi"}))
        .unwrap();
    let e2 = store
        .append_event(&s2.id, EventType::UserMessage, &json!({"text": "olá"}))
        .unwrap();
    let e3 = store
        .append_event(&s1.id, EventType::AssistantMessage, &json!({"text": "ok"}))
        .unwrap();
    assert!(e1.id < e2.id && e2.id < e3.id);
    assert_eq!(store.last_event_id().unwrap(), e3.id);

    let da_s1 = store.list_events(&s1.id, 0, 100).unwrap();
    assert_eq!(
        da_s1.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![e1.id, e3.id]
    );
    assert_eq!(da_s1[0].payload["text"], "oi");
    assert_eq!(store.list_events(&s1.id, e1.id, 100).unwrap().len(), 1);
    assert_eq!(store.list_events(&s1.id, 0, 1).unwrap().len(), 1);
    // Replay global depois de um `lastEventId`.
    let depois = store.list_events_after(e1.id, 100).unwrap();
    assert_eq!(
        depois.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![e2.id, e3.id]
    );

    // Sessão inexistente não grava nada.
    assert!(matches!(
        store.append_event("nada", EventType::Error, &json!({})),
        Err(StoreError::NotFound { .. })
    ));
}

#[test]
fn pedidos_de_permissao_pendentes() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "a");
    let w = workspace(&store, &r, "um");
    let s = session(&store, &w);
    let outra = session(&store, &w);
    let pedido = |id: &str| json!({"requestId": id, "toolName": "Bash"});
    for id in ["r1", "r2", "r3"] {
        store
            .append_event(&s.id, EventType::PermissionRequest, &pedido(id))
            .unwrap();
    }
    store
        .append_event(&outra.id, EventType::PermissionRequest, &pedido("r1"))
        .unwrap();
    store
        .append_event(
            &s.id,
            EventType::PermissionResolved,
            &json!({"requestId": "r2", "decision": "allow"}),
        )
        .unwrap();
    let pendentes = store.pending_permission_requests(&s.id).unwrap();
    let ids: Vec<_> = pendentes
        .iter()
        .map(|e| e.payload["requestId"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["r1", "r3"]);
    assert_eq!(
        store.pending_permission_requests(&outra.id).unwrap().len(),
        1
    );
}

#[test]
fn esquece_o_id_do_agente() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "a");
    let w = workspace(&store, &r, "um");
    let s = session(&store, &w);
    store.set_agent_session_id(&s.id, "abc").unwrap();
    assert_eq!(
        store
            .clear_agent_session_id(&s.id)
            .unwrap()
            .agent_session_id,
        None
    );
}

#[test]
fn log_de_eventos_rejeita_update_e_delete() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("aidle.db");
    let store = Store::open(&path).unwrap();
    let r = repo(&store, "a");
    let w = workspace(&store, &r, "um");
    let s = session(&store, &w);
    store
        .append_event(&s.id, EventType::Status, &json!({}))
        .unwrap();

    let conn = rusqlite_conn(&path);
    assert!(
        conn.execute("UPDATE session_events SET payload = '{}'", [])
            .is_err()
    );
    assert!(conn.execute("DELETE FROM session_events", []).is_err());
}

#[test]
fn custo_da_sessao_soma_a_diferenca_por_turno() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "a");
    let w = workspace(&store, &r, "um");
    let s = session(&store, &w);
    let outra = session(&store, &w);
    assert_eq!(store.session_cost_usd(&s.id).unwrap(), 0.0);

    for c in [0.0056, 0.0031] {
        store
            .append_event(
                &s.id,
                EventType::Usage,
                &json!({"turnCostUsd": c, "outputTokens": 10}),
            )
            .unwrap();
    }
    store
        .append_event(
            &s.id,
            EventType::AssistantMessage,
            &json!({"turnCostUsd": 99}),
        )
        .unwrap(); // só `usage` conta
    store
        .append_event(&outra.id, EventType::Usage, &json!({"turnCostUsd": 1.0}))
        .unwrap();
    let total = store.session_cost_usd(&s.id).unwrap();
    assert!((total - 0.0087).abs() < 1e-9, "total = {total}");
}

#[test]
fn reconciliacao_devolve_sessoes_vivas_para_idle() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "a");
    let w = workspace(&store, &r, "um");
    let rodando = session(&store, &w);
    let esperando = session(&store, &w);
    let parada = session(&store, &w);
    store
        .set_session_state(&rodando.id, SessionState::Running)
        .unwrap();
    store
        .set_session_state(&esperando.id, SessionState::WaitingForUser)
        .unwrap();
    store
        .set_session_state(&parada.id, SessionState::Failed)
        .unwrap();

    let afetadas = store.reset_live_sessions().unwrap();
    assert_eq!(afetadas.len(), 2);
    assert_eq!(
        store.get_session(&rodando.id).unwrap().state,
        SessionState::Idle
    );
    assert_eq!(
        store.get_session(&esperando.id).unwrap().state,
        SessionState::Idle
    );
    assert_eq!(
        store.get_session(&parada.id).unwrap().state,
        SessionState::Failed
    );
}

#[test]
fn json_dos_modelos_usa_camel_case_e_textos_do_dominio() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "a");
    let w = workspace(&store, &r, "um");
    let v = serde_json::to_value(&w).unwrap();
    assert_eq!(v["repositoryId"], r.id);
    assert_eq!(v["state"], "creating");
    assert_eq!(v["status"], "in_progress");
    let s = session(&store, &w);
    let e = store
        .append_event(&s.id, EventType::PermissionRequest, &json!({}))
        .unwrap();
    let v = serde_json::to_value(&e).unwrap();
    assert_eq!(v["type"], "permission_request");
    assert_eq!(v["sessionId"], s.id);
    assert_eq!(
        serde_json::to_value(PermissionMode::AcceptEdits).unwrap(),
        "accept-edits"
    );
}

#[test]
fn historico_guarda_uso_pr_solto_e_sessao_excluida() {
    let store = Store::open_in_memory().unwrap();
    let repo = repo(&store, "app");
    let ws = workspace(&store, &repo, "kyoto");
    let usage = |s: &Session, n: i64| {
        let p = serde_json::json!({"inputTokens": n, "outputTokens": 2 * n,
            "cacheReadTokens": 3 * n, "cacheCreationTokens": 4 * n, "turnCostUsd": 0.5});
        store.append_event(&s.id, EventType::Usage, &p).unwrap();
    };
    let kept = session(&store, &ws);
    usage(&kept, 10);
    usage(&kept, 1);
    let gone = session(&store, &ws);
    usage(&gone, 5);
    store.delete_session(&gone.id).unwrap();
    let link = PullRequestLink {
        number: 7,
        url: "https://example.test/pr/7".into(),
        state: "merged".into(),
    };
    store.link_pull_request(&ws.id, &link).unwrap();
    let continued = store.continue_workspace(&ws.id, "next", "main").unwrap();
    assert_eq!(continued.pull_request, None);
    assert!(store.workspace_history().unwrap().is_empty());

    store.archive_workspace(&ws.id).unwrap();
    let history = store.workspace_history().unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].repository_name, "app");
    assert_eq!(history[0].pull_requests, vec![link]);
    let got: Vec<_> = history[0]
        .sessions
        .iter()
        .map(|s| (s.session_id.as_str(), s.turns, s.input_tokens, s.cost_usd))
        .collect();
    assert_eq!(
        got,
        vec![
            (kept.id.as_str(), 2, 11, 1.0),
            (gone.id.as_str(), 1, 5, 0.5)
        ]
    );
}

fn say(store: &Store, session: &Session, kind: EventType, text: &str) -> i64 {
    store
        .append_event(&session.id, kind, &json!({"text": text}))
        .unwrap()
        .id
}

#[test]
fn busca_acha_mensagens_ignora_acento_e_aceita_prefixo() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "api");
    let w = workspace(&store, &r, "um");
    let s = session(&store, &w);
    let ask = say(
        &store,
        &s,
        EventType::UserMessage,
        "Como configurar o login?",
    );
    let answer = say(
        &store,
        &s,
        EventType::AssistantMessage,
        "A configuração do login fica em auth.rs",
    );
    // ferramentas não são conversa
    store
        .append_event(
            &s.id,
            EventType::ToolUse,
            &json!({"name": "Bash", "input": {"command": "grep login"}}),
        )
        .unwrap();
    // texto vazio não entra
    say(&store, &s, EventType::AssistantMessage, "  ");

    let hits = store.search_messages("login", 10).unwrap();
    let mut ids: Vec<i64> = hits.iter().map(|h| h.event_id).collect();
    ids.sort();
    assert_eq!(ids, [ask, answer]);
    let hit = hits.iter().find(|h| h.event_id == ask).unwrap();
    assert!(hit.from_user);
    assert_eq!(hit.session_id, s.id);
    assert_eq!(hit.workspace_id, w.id);
    assert_eq!(hit.repository_name, "api");
    assert!(!hit.archived);
    assert!(
        hit.snippet
            .contains(&format!("{MATCH_START}login{MATCH_END}"))
    );

    // sem acento acha com acento, e prefixo funciona
    let hits = store.search_messages("configuracao", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].event_id, answer);
    assert!(!hits[0].from_user);
    assert_eq!(store.search_messages("config", 10).unwrap().len(), 2);
    // todas as palavras precisam aparecer
    assert_eq!(store.search_messages("login auth", 10).unwrap().len(), 1);
    assert!(
        store
            .search_messages("login banana", 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn busca_nao_quebra_com_sintaxe_do_fts_e_respeita_o_limite() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "api");
    let w = workspace(&store, &r, "um");
    let s = session(&store, &w);
    for i in 0..5 {
        say(
            &store,
            &s,
            EventType::UserMessage,
            &format!("c++ foo-bar {i}"),
        );
    }
    for q in [
        "", "   ", "\"", "c++", "foo-bar", "a OR b", "NEAR(", "*", "col:x", "'; DROP",
    ] {
        store.search_messages(q, 10).unwrap();
    }
    assert_eq!(store.search_messages("foo-bar", 10).unwrap().len(), 5);
    assert_eq!(store.search_messages("foo-bar", 2).unwrap().len(), 2);
    assert_eq!(match_query("foo-bar!"), Some("\"foo\"* \"bar\"*".into()));
    assert_eq!(match_query("-- !!"), None);
    assert_eq!(match_query("c++ ui"), Some("\"c\" \"ui\"".into()));
}

#[test]
fn busca_marca_arquivados_e_esquece_sessao_excluida() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "api");
    let w = workspace(&store, &r, "um");
    let keep = session(&store, &w);
    let gone = session(&store, &w);
    say(
        &store,
        &keep,
        EventType::UserMessage,
        "banana na sessão que fica",
    );
    say(
        &store,
        &gone,
        EventType::UserMessage,
        "banana na sessão excluída",
    );
    assert_eq!(store.search_messages("banana", 10).unwrap().len(), 2);

    store.delete_session(&gone.id).unwrap();
    let hits = store.search_messages("banana", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].session_id, keep.id);

    store.archive_workspace(&w.id).unwrap();
    assert!(store.search_messages("banana", 10).unwrap()[0].archived);
}

fn task_update(store: &Store, session: &Session, text: &str) {
    store
        .append_event(
            &session.id,
            EventType::UserMessage,
            &json!({"source": "task_update", "text": text}),
        )
        .unwrap();
}

#[test]
fn avisos_de_tarefas_nao_entram_na_busca() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "api");
    let w = workspace(&store, &r, "um");
    let s = session(&store, &w);
    task_update(&store, &s, "[task update] a tarefa do pêssego terminou");
    let mine = say(&store, &s, EventType::UserMessage, "e o pêssego?");
    let hits = store.search_messages("pessego", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].event_id, mine);
}

#[test]
fn compactacao_automatica_nao_entra_na_busca() {
    let store = Store::open_in_memory().unwrap();
    let r = repo(&store, "api");
    let w = workspace(&store, &r, "um");
    let s = session(&store, &w);
    store
        .append_event(
            &s.id,
            EventType::UserMessage,
            &json!({"source": "auto_compact", "text": "/compact abacate"}),
        )
        .unwrap();
    let mine = say(&store, &s, EventType::UserMessage, "e o abacate?");
    let hits = store.search_messages("abacate", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].event_id, mine);
}

#[test]
fn migracao_da_busca_indexa_o_que_ja_existia() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("aidle.db");
    let id = {
        let store = Store::open(&path).unwrap();
        let r = repo(&store, "api");
        let w = workspace(&store, &r, "um");
        let s = session(&store, &w);
        // indexado pela 0012 e tirado do índice pela 0016
        task_update(&store, &s, "[task update] pêssego");
        say(
            &store,
            &s,
            EventType::UserMessage,
            "mensagem antiga sobre pêssego",
        )
    };
    // volta o banco ao estado anterior à busca
    let conn = rusqlite_conn(&path);
    conn.execute_batch(
        "DROP TRIGGER message_search_insert; DROP TRIGGER message_search_delete; \
         DROP TABLE message_search; ALTER TABLE repositories DROP COLUMN memory; \
         ALTER TABLE repositories DROP COLUMN named_scripts; DROP INDEX idx_one_conductor; \
         ALTER TABLE workspaces DROP COLUMN kind; ALTER TABLE workspaces DROP COLUMN parent_session_id; \
         PRAGMA user_version = 11;",
    )
    .unwrap();
    drop(conn);

    let store = Store::open(&path).unwrap();
    let hits = store.search_messages("pessego", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].event_id, id);
}

#[test]
fn memoria_recupera_de_outras_conversas_so_do_mesmo_repositorio() {
    let store = Store::open_in_memory().unwrap();
    let api = repo(&store, "api");
    let site = repo(&store, "site");
    let old = workspace(&store, &api, "velho");
    let old_s = session(&store, &old);
    let note = say(
        &store,
        &old_s,
        EventType::AssistantMessage,
        "The checkout rounding bug was in cart.js: totals must round half up.",
    );
    say(
        &store,
        &old_s,
        EventType::UserMessage,
        "Thanks, unrelated chatter",
    );
    store.archive_workspace(&old.id).unwrap();
    // outro repositório com o mesmo assunto: não pode vazar
    let other = workspace(&store, &site, "outro");
    let other_s = session(&store, &other);
    say(
        &store,
        &other_s,
        EventType::AssistantMessage,
        "checkout rounding secret of another repo",
    );

    let now = workspace(&store, &api, "novo");
    let now_s = session(&store, &now);
    say(
        &store,
        &now_s,
        EventType::UserMessage,
        "checkout rounding again",
    );

    let notes = store
        .recall(&api.id, &now_s.id, "Fix the checkout rounding issue", 5)
        .unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].event_id, note);
    assert_eq!(notes[0].workspace_name, "velho");
    assert!(!notes[0].from_user);
    assert!(notes[0].text.contains("round half up"));

    // a própria conversa e mensagens sem palavras suficientes não buscam nada
    let others = store
        .recall(&api.id, &old_s.id, "checkout rounding", 5)
        .unwrap();
    assert!(others.iter().all(|n| n.session_id != old_s.id));
    assert!(
        store
            .recall(&api.id, &now_s.id, "fix the bug please", 5)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn palavras_chave_da_memoria_ignoram_o_que_nao_diz_nada() {
    assert_eq!(
        recall_query("Please fix the checkout rounding, 2024!"),
        Some("\"checkout\" OR \"rounding\"".into())
    );
    // repetidas contam uma vez; curtas, números e palavras comuns não contam
    assert_eq!(recall_query("login login login"), None);
    assert_eq!(recall_query("fix the bug in 12345"), None);
    assert_eq!(recall_query("quero fazer isso com você"), None);
    assert!(recall_query("configuração do ambiente").is_some());
}
