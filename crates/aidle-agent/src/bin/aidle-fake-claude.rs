// SPDX-License-Identifier: AGPL-3.0-or-later

//! Agente falso para testes: imita o `claude -p --input-format stream-json ...` com cenários
//! determinísticos escolhidos pelo texto da mensagem do usuário. Não é parte do produto.
//!
//! | Mensagem          | Comportamento                                                      |
//! |-------------------|--------------------------------------------------------------------|
//! | `echo <x>`        | responde `echo: <x>` (com deltas se `--include-partial-messages`)  |
//! | `tool <cmd>`      | tool_use + pedido de permissão; segue conforme a resposta          |
//! | `later`           | responde `pronto` depois de 2 s                                    |
//! | `slow`            | começa a responder e trava (teste de cancelamento)                 |
//! | `crash`           | escreve em stderr e sai com código 2                               |
//! | `args`            | responde com a linha de comando recebida                           |
//! | `controls`        | responde com os `control_request` recebidos                        |
//! | `/compact`        | avisa que compactou a conversa                                     |
//! | `/clear`          | recomeça a conversa, com outro `session_id`                        |
//!
//! Cada turno custa 0,01 USD e o `total_cost_usd` é acumulado por processo, como no real.

use std::io::{BufRead, Write};

use serde_json::{Value, json};

fn emit(v: Value) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{v}").unwrap();
    out.flush().unwrap();
}

fn main() {
    // nos testes, o próprio falso faz o papel de supervisor
    if std::env::args().nth(1).as_deref() == Some(aidle_agent::HOST_ARG) {
        std::process::exit(aidle_agent::run_host(std::env::args_os().skip(2)));
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let partial = args.iter().any(|a| a == "--include-partial-messages");
    let resume = flag("--resume");

    if let Some(id) = &resume
        && id.starts_with("inexistente")
    {
        eprintln!("No conversation found with session ID: {id}");
        std::process::exit(1);
    }

    let mut session_id = resume.unwrap_or_else(|| {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        format!("fake-{n}")
    });
    let mut turns = 0u32;
    let mut started = false;
    let mut msg_n = 0u32;
    let mut controls: Vec<String> = Vec::new();

    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    while let Some(Ok(line)) = lines.next() {
        let Ok(v) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if v["type"] == "control_request" {
            controls.push(v["request"].to_string());
        }
        if v["type"] != "user" {
            continue;
        }
        let text = v["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        turns += 1;

        emit(
            json!({"type":"system","subtype":"session_state_changed","state":"running","session_id":session_id}),
        );
        if !started {
            started = true;
            emit(
                json!({"type":"system","subtype":"init","session_id":session_id,"model":"fake-model",
                    "tools":["mcp__fake__echo"],"mcp_servers":[{"name":"fake","status":"connected"}]}),
            );
        }

        let mut say = |text: &str| {
            msg_n += 1;
            if partial {
                for w in text.split_inclusive(' ') {
                    emit(
                        json!({"type":"stream_event","event":{"type":"content_block_delta",
                        "delta":{"type":"text_delta","text":w}},"session_id":session_id}),
                    );
                }
            }
            emit(
                json!({"type":"assistant","message":{"id":format!("msg_{msg_n}"),"role":"assistant",
                "content":[{"type":"text","text":text}]},"session_id":session_id}),
            );
        };

        if text == "crash" {
            eprintln!("boom: falha simulada");
            std::process::exit(2);
        } else if text == "slow" {
            say("começando");
            std::thread::sleep(std::time::Duration::from_secs(60));
        } else if text == "later" {
            std::thread::sleep(std::time::Duration::from_secs(2));
            say("pronto");
        } else if text == "partial" {
            // deltas sem a mensagem completa, como um turno interrompido no meio da resposta
            for w in ["metade ", "da ", "resposta"] {
                emit(
                    json!({"type":"stream_event","event":{"type":"content_block_delta",
                    "delta":{"type":"text_delta","text":w}},"session_id":session_id}),
                );
            }
            std::thread::sleep(std::time::Duration::from_secs(60));
        } else if text == "ask" || text == "plan" {
            let (tool, input) = if text == "ask" {
                (
                    "AskUserQuestion",
                    json!({"questions":[{"question":"Qual cor?","header":"Cor","multiSelect":false,
                    "options":[{"label":"Azul"},{"label":"Verde"}]}]}),
                )
            } else {
                ("ExitPlanMode", json!({"plan":"# Plano"}))
            };
            emit(
                json!({"type":"control_request","request_id":format!("req-{turns}"),"request":{
                "subtype":"can_use_tool","tool_name":tool,"input":input,"tool_use_id":format!("toolu_{turns}")}}),
            );
            let reply = loop {
                let Some(Ok(l)) = lines.next() else { return };
                let r: Value = serde_json::from_str(&l).unwrap_or(Value::Null);
                if r["type"] == "control_request" {
                    controls.push(r["request"].to_string());
                }
                if r["type"] == "control_response" {
                    break r["response"]["response"].clone();
                }
            };
            if text == "plan" && reply["behavior"] == "allow" {
                emit(
                    json!({"type":"system","subtype":"status","permissionMode":"default","session_id":session_id}),
                );
            }
            say(&format!("respostas: {}", reply["updatedInput"]["answers"]));
        } else if text == "controls" {
            say(&controls.join("\n"));
        } else if text == "/compact" {
            emit(
                json!({"type":"system","subtype":"compact_boundary","session_id":session_id,
                "compact_metadata":{"trigger":"manual","pre_tokens":1000,"post_tokens":200}}),
            );
        } else if text == "/clear" {
            emit(json!({"type":"conversation_reset","trigger":"clear","session_id":session_id}));
            session_id = format!("{session_id}-cleared");
            emit(
                json!({"type":"system","subtype":"init","session_id":session_id,"model":"fake-model",
                    "tools":[],"mcp_servers":[]}),
            );
        } else if text == "args" {
            say(&args.join(" "));
        } else if let Some(cmd) = text.strip_prefix("tool ") {
            let tool_use_id = format!("toolu_{turns}");
            let input = json!({"command": cmd, "description": format!("Run {cmd}")});
            emit(
                json!({"type":"assistant","message":{"id":"msg_tool","role":"assistant","content":[
                {"type":"tool_use","id":tool_use_id,"name":"Bash","input":input}]},"session_id":session_id}),
            );
            emit(
                json!({"type":"system","subtype":"session_state_changed","state":"requires_action","session_id":session_id}),
            );
            emit(
                json!({"type":"control_request","request_id":format!("req-{turns}"),"request":{
                "subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash","input":input,
                "description":format!("Run {cmd}"),"tool_use_id":tool_use_id,
                "permission_suggestions":[
                    {"type":"addRules","rules":[{"toolName":"Bash","ruleContent":cmd}],"behavior":"allow","destination":"localSettings"},
                    {"type":"setMode","mode":"acceptEdits","destination":"session"}]}}),
            );
            // bloqueia até a resposta, como o agente de verdade
            let reply = loop {
                let Some(Ok(l)) = lines.next() else { return };
                let r: Value = serde_json::from_str(&l).unwrap_or(Value::Null);
                if r["type"] == "control_request" {
                    controls.push(r["request"].to_string());
                }
                if r["type"] == "control_response" {
                    break r["response"]["response"].clone();
                }
            };
            emit(
                json!({"type":"system","subtype":"session_state_changed","state":"running","session_id":session_id}),
            );
            let (is_error, content) = if reply["behavior"] == "allow" {
                let rules = reply["updatedPermissions"].as_array().map_or(0, Vec::len);
                let dest = reply["updatedPermissions"][0]["destination"]
                    .as_str()
                    .unwrap_or("-");
                (
                    false,
                    format!(
                        "ok (input={}, regras={rules}, destino={dest})",
                        reply["updatedInput"]["command"].as_str().unwrap_or("?")
                    ),
                )
            } else {
                (
                    true,
                    reply["message"].as_str().unwrap_or("negado").to_string(),
                )
            };
            emit(json!({"type":"user","message":{"role":"user","content":[
                {"tool_use_id":tool_use_id,"type":"tool_result","content":content,"is_error":is_error}]},"session_id":session_id}));
            say(if is_error {
                "não consegui executar"
            } else {
                "feito"
            });
        } else {
            say(&format!(
                "echo: {}",
                text.strip_prefix("echo ").unwrap_or(&text)
            ));
        }

        emit(
            json!({"type":"rate_limit_event","rate_limit_info":{"unifiedWindows":{
            "five_hour":{"utilization":0.25},"seven_day":{"utilization":0.5}}}}),
        );
        emit(json!({"type":"result","subtype":"success","is_error":false,
            "modelUsage":{"fake-model":{"contextWindow":200000}},
            "total_cost_usd": 0.01 * f64::from(turns),"session_id":session_id,
            "usage":{"input_tokens":3,"output_tokens":7,"cache_read_input_tokens":100,"cache_creation_input_tokens":50}}));
        emit(
            json!({"type":"system","subtype":"session_state_changed","state":"idle","session_id":session_id}),
        );
    }
}
