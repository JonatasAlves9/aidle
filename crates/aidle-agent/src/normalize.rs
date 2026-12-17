// SPDX-License-Identifier: AGPL-3.0-or-later
use serde_json::Value;

use crate::event::{AgentEvent, ContextUsage, McpServer, RateLimits, TurnUsage};
use crate::process::AgentPermissionMode;

/// Converte as linhas do stdout do Claude Code em [`AgentEvent`]s.
///
/// Guarda o que precisa para fechar um turno. `total_cost_usd` é acumulado por processo (spike
/// M1), então o custo do turno é a diferença para o `result` anterior. Um processo novo
/// (inclusive com `--resume`) começa do zero, e por isso cada processo tem o seu `Normalizer`.
/// O tamanho do contexto vem da última resposta da conversa principal (não de subagentes).
#[derive(Debug, Default)]
pub struct Normalizer {
    last_total_cost: f64,
    context_tokens: Option<u64>,
    /// Janela informada a pedido, no início do turno.
    context_window: Option<u64>,
    /// O último `Progress` emitido, para não repetir.
    progress: Option<(ContextUsage, Option<RateLimits>)>,
    model: String,
    limits: Option<RateLimits>,
    api_key_source: Option<String>,
    mcp_servers: Option<Vec<McpServer>>,
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn opt(v: &Value) -> Option<String> {
    v.as_str().filter(|x| !x.is_empty()).map(String::from)
}

/// A janela do modelo da conversa principal; sem ele na lista, a maior.
fn context_window(model_usage: &Value, model: &str) -> Option<u64> {
    let window = |v: &Value| v["contextWindow"].as_u64();
    window(&model_usage[model])
        .or_else(|| model_usage.as_object()?.values().filter_map(window).max())
}

/// `content` de um `tool_result` é texto ou uma lista de blocos `{type: "text", text}`.
fn tool_content(v: &Value) -> String {
    match v {
        Value::String(t) => t.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Os servidores do `init`, cada um com a contagem das suas ferramentas. Nas ferramentas o nome
/// do servidor vem como `mcp__<nome>__<ferramenta>`, com `.`, `:` e espaços trocados por `_`.
fn mcp_servers(init: &Value) -> Option<Vec<McpServer>> {
    let tools: Vec<&str> = init["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let count = |name: &str| {
        let safe: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let prefix = format!("mcp__{safe}__");
        tools.iter().filter(|t| t.starts_with(&prefix)).count() as u32
    };
    let servers = init["mcp_servers"].as_array()?;
    Some(
        servers
            .iter()
            .map(|m| McpServer {
                name: s(&m["name"]),
                status: s(&m["status"]),
                tools: count(&s(&m["name"])),
            })
            .collect(),
    )
}

fn usage(v: &Value) -> TurnUsage {
    let n = |k: &str| v[k].as_u64().unwrap_or(0);
    TurnUsage {
        input_tokens: n("input_tokens"),
        output_tokens: n("output_tokens"),
        cache_read_tokens: n("cache_read_input_tokens"),
        cache_creation_tokens: n("cache_creation_input_tokens"),
    }
}

impl Normalizer {
    /// Os blocos de uma mensagem do agente.
    fn content(v: &Value) -> Vec<AgentEvent> {
        v["message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|b| match b["type"].as_str() {
                Some("text") => Some(AgentEvent::AssistantMessage {
                    message_id: s(&v["message"]["id"]),
                    text: s(&b["text"]),
                }),
                Some("tool_use") => Some(AgentEvent::ToolUse {
                    tool_use_id: s(&b["id"]),
                    name: s(&b["name"]),
                    input: b["input"].clone(),
                }),
                _ => None,
            })
            .collect()
    }

    /// Um `Progress`, se algo mudou desde o anterior.
    fn progress(&mut self, tokens: Option<u64>) -> Vec<AgentEvent> {
        let window = self.context_window;
        let now = (ContextUsage { tokens, window }, self.limits);
        if self.progress == Some(now) {
            return vec![];
        }
        self.progress = Some(now);
        vec![AgentEvent::Progress {
            context: now.0,
            limits: now.1,
        }]
    }

    /// Uma linha pode virar zero, um ou vários eventos. Linhas que não são JSON, e tipos que o
    /// daemon não usa (hooks, lista de comandos), viram lista vazia.
    pub fn feed(&mut self, line: &str) -> Vec<AgentEvent> {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return vec![];
        };
        let sub = v["subtype"].as_str().unwrap_or_default();
        match v["type"].as_str().unwrap_or_default() {
            "system" => match sub {
                "init" => {
                    self.api_key_source = opt(&v["apiKeySource"]);
                    self.mcp_servers = mcp_servers(&v);
                    vec![AgentEvent::Started {
                        agent_session_id: s(&v["session_id"]),
                        model: s(&v["model"]),
                    }]
                }
                "session_state_changed" => vec![AgentEvent::StateChanged {
                    state: s(&v["state"]),
                }],
                // `status` também avisa trocas de modo. Modos que o Aidle não oferece são ignorados.
                "status" => match v["permissionMode"].as_str() {
                    Some("default" | "manual") => Some(AgentPermissionMode::Ask),
                    Some("plan") => Some(AgentPermissionMode::Plan),
                    Some("acceptEdits") => Some(AgentPermissionMode::AcceptEdits),
                    Some("auto") => Some(AgentPermissionMode::Auto),
                    _ => None,
                }
                .map(|mode| AgentEvent::PermissionModeChanged { mode })
                .into_iter()
                .collect(),
                "compact_boundary" => {
                    let meta = &v["compact_metadata"];
                    let post_tokens = meta["post_tokens"].as_u64();
                    self.context_tokens = post_tokens;
                    vec![AgentEvent::ContextCompacted {
                        automatic: meta["trigger"] == "auto",
                        pre_tokens: meta["pre_tokens"].as_u64(),
                        post_tokens,
                    }]
                }
                _ => vec![],
            },
            "conversation_reset" => {
                self.context_tokens = None;
                vec![AgentEvent::ContextCleared]
            }
            "rate_limit_event" => {
                let windows = &v["rate_limit_info"]["unifiedWindows"];
                let used = |k: &str| windows[k]["utilization"].as_f64();
                let limits = RateLimits {
                    five_hour: used("five_hour"),
                    seven_day: used("seven_day"),
                };
                if limits == RateLimits::default() {
                    return vec![];
                }
                self.limits = Some(limits);
                self.progress(self.context_tokens)
            }
            // `<synthetic>` é resposta escrita pela própria CLI, com o uso zerado.
            "assistant"
                if v["parent_tool_use_id"].is_null()
                    && v["message"]["usage"].is_object()
                    && v["message"]["model"] != "<synthetic>" =>
            {
                let u = usage(&v["message"]["usage"]);
                self.context_tokens = Some(
                    u.input_tokens
                        + u.output_tokens
                        + u.cache_read_tokens
                        + u.cache_creation_tokens,
                );
                self.model = s(&v["message"]["model"]);
                let mut events = Self::content(&v);
                events.extend(self.progress(self.context_tokens));
                events
            }
            "assistant" => Self::content(&v),
            "user" => v["message"]["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|b| b["type"] == "tool_result")
                .map(|b| AgentEvent::ToolResult {
                    tool_use_id: s(&b["tool_use_id"]),
                    is_error: b["is_error"].as_bool().unwrap_or(false),
                    content: tool_content(&b["content"]),
                })
                .collect(),
            // a resposta do `get_context_usage` que o adapter pede no `init`
            "control_response" if v["response"]["response"]["maxTokens"].is_u64() => {
                let body = &v["response"]["response"];
                self.context_window = body["maxTokens"].as_u64();
                // a estimativa só vale enquanto não há resposta do modelo para contar
                self.progress(self.context_tokens.or(body["totalTokens"].as_u64()))
            }
            "control_request" if v["request"]["subtype"] == "can_use_tool" => {
                let r = &v["request"];
                vec![AgentEvent::PermissionRequest {
                    request_id: s(&v["request_id"]),
                    tool_use_id: opt(&r["tool_use_id"]),
                    tool_name: s(&r["tool_name"]),
                    input: r["input"].clone(),
                    description: opt(&r["description"]),
                    suggestions: r["permission_suggestions"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default(),
                }]
            }
            "stream_event" => {
                let d = &v["event"]["delta"];
                if d["type"] == "text_delta" {
                    vec![AgentEvent::TextDelta {
                        text: s(&d["text"]),
                    }]
                } else {
                    vec![]
                }
            }
            "result" => {
                let total = v["total_cost_usd"].as_f64().unwrap_or(0.0);
                let turn_cost_usd = (total - self.last_total_cost).max(0.0);
                self.last_total_cost = total;
                let failed = sub != "success" || v["is_error"].as_bool().unwrap_or(false);
                let error = failed.then(|| {
                    opt(&v["result"])
                        .or_else(|| {
                            let errs: Vec<&str> = v["errors"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Value::as_str)
                                .collect();
                            (!errs.is_empty()).then(|| errs.join("; "))
                        })
                        .unwrap_or_else(|| sub.to_string())
                });
                vec![AgentEvent::TurnFinished {
                    ok: !failed,
                    error,
                    turn_cost_usd,
                    usage: usage(&v["usage"]),
                    context: ContextUsage {
                        tokens: self.context_tokens,
                        window: context_window(&v["modelUsage"], &self.model),
                    },
                    limits: self.limits,
                    api_key_source: self.api_key_source.clone(),
                    mcp_servers: self.mcp_servers.clone(),
                }]
            }
            _ => vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn one(n: &mut Normalizer, v: Value) -> AgentEvent {
        let mut evs = n.feed(&v.to_string());
        assert_eq!(evs.len(), 1, "{evs:?}");
        evs.remove(0)
    }

    // As amostras abaixo foram capturadas do Claude Code 2.1.337 (campos de ruído removidos).

    #[test]
    fn uso_no_meio_do_turno() {
        let mut n = Normalizer::default();
        let progress = |tokens, window, limits| AgentEvent::Progress {
            context: ContextUsage { tokens, window },
            limits,
        };
        let asked = json!({"type":"control_response","response":{"subtype":"success",
            "request_id":"aidle-context","response":{"totalTokens":900,"maxTokens":200000}}});
        assert_eq!(one(&mut n, asked), progress(Some(900), Some(200000), None));

        let answer = json!({"type":"assistant","message":{"id":"m","model":"x","content":[],
            "usage":{"input_tokens":1000,"output_tokens":50}}});
        assert_eq!(
            one(&mut n, answer.clone()),
            progress(Some(1050), Some(200000), None)
        );
        // o mesmo uso de novo (outro bloco da mesma resposta) não repete o aviso
        assert!(n.feed(&answer.to_string()).is_empty());

        let rate = json!({"type":"rate_limit_event","rate_limit_info":{"unifiedWindows":{
            "five_hour":{"utilization":0.5}}}});
        let limits = RateLimits {
            five_hour: Some(0.5),
            seven_day: None,
        };
        assert_eq!(
            one(&mut n, rate),
            progress(Some(1050), Some(200000), Some(limits))
        );
    }

    #[test]
    fn init_e_estado() {
        let mut n = Normalizer::default();
        assert_eq!(
            one(
                &mut n,
                json!({"type":"system","subtype":"init","session_id":"abc","model":"claude-sonnet-5-5","tools":[]})
            ),
            AgentEvent::Started {
                agent_session_id: "abc".into(),
                model: "claude-sonnet-5-5".into()
            }
        );
        assert_eq!(
            one(
                &mut n,
                json!({"type":"system","subtype":"session_state_changed","state":"requires_action"})
            ),
            AgentEvent::StateChanged {
                state: "requires_action".into()
            }
        );
        assert!(
            n.feed(r#"{"type":"system","subtype":"hook_started"}"#)
                .is_empty()
        );
        assert!(n.feed(r#"{"type":"rate_limit_event"}"#).is_empty());
        assert!(n.feed("isto não é json").is_empty());
    }

    #[test]
    fn mensagem_tool_use_e_tool_result() {
        let mut n = Normalizer::default();
        let evs = n.feed(
            &json!({"type":"assistant","message":{"id":"msg_1","content":[
                {"type":"text","text":"vou rodar"},
                {"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"touch ola.txt"}}
            ]}})
            .to_string(),
        );
        assert_eq!(
            evs,
            vec![
                AgentEvent::AssistantMessage {
                    message_id: "msg_1".into(),
                    text: "vou rodar".into()
                },
                AgentEvent::ToolUse {
                    tool_use_id: "toolu_1".into(),
                    name: "Bash".into(),
                    input: json!({"command":"touch ola.txt"})
                },
            ]
        );

        // `content` em texto e em blocos
        let r = one(
            &mut n,
            json!({"type":"user","message":{"role":"user","content":[
            {"tool_use_id":"toolu_1","type":"tool_result","content":"(Bash completed with no output)","is_error":false}]}}),
        );
        assert_eq!(
            r,
            AgentEvent::ToolResult {
                tool_use_id: "toolu_1".into(),
                is_error: false,
                content: "(Bash completed with no output)".into()
            }
        );
        let r = one(
            &mut n,
            json!({"type":"user","message":{"content":[
            {"tool_use_id":"t2","type":"tool_result","is_error":true,"content":[{"type":"text","text":"a"},{"type":"text","text":"b"}]}]}}),
        );
        assert_eq!(
            r,
            AgentEvent::ToolResult {
                tool_use_id: "t2".into(),
                is_error: true,
                content: "a\nb".into()
            }
        );
        // mensagem de texto do usuário (eco) não vira evento
        assert!(
            n.feed(&json!({"type":"user","message":{"content":"oi"}}).to_string())
                .is_empty()
        );
    }

    #[test]
    fn pedido_de_permissao() {
        let mut n = Normalizer::default();
        let e = one(
            &mut n,
            json!({"type":"control_request","request_id":"r1","request":{
            "subtype":"can_use_tool","tool_name":"Bash","input":{"command":"touch ola.txt"},
            "description":"Create empty file","tool_use_id":"toolu_1",
            "permission_suggestions":[{"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"touch ola.txt"}],"behavior":"allow","destination":"localSettings"}]}}),
        );
        let AgentEvent::PermissionRequest {
            request_id,
            tool_use_id,
            tool_name,
            description,
            suggestions,
            ..
        } = e
        else {
            panic!("não é PermissionRequest")
        };
        assert_eq!((request_id.as_str(), tool_name.as_str()), ("r1", "Bash"));
        assert_eq!(tool_use_id.as_deref(), Some("toolu_1"));
        assert_eq!(description.as_deref(), Some("Create empty file"));
        assert_eq!(suggestions.len(), 1);
        // outros control_request não são pedidos de permissão
        assert!(n.feed(r#"{"type":"control_request","request_id":"x","request":{"subtype":"hook_callback"}}"#).is_empty());
    }

    #[test]
    fn delta_de_texto() {
        let mut n = Normalizer::default();
        assert_eq!(
            one(
                &mut n,
                json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"ol"}}})
            ),
            AgentEvent::TextDelta { text: "ol".into() }
        );
        assert!(
            n.feed(r#"{"type":"stream_event","event":{"type":"message_start"}}"#)
                .is_empty()
        );
    }

    #[test]
    fn custo_do_turno_e_a_diferenca_do_acumulado() {
        let result = |total: f64| {
            json!({"type":"result","subtype":"success","is_error":false,"total_cost_usd":total,
            "usage":{"input_tokens":4,"output_tokens":87,"cache_read_input_tokens":37254,"cache_creation_input_tokens":23392}})
        };
        let cost = |e: AgentEvent| match e {
            AgentEvent::TurnFinished { turn_cost_usd, .. } => turn_cost_usd,
            other => panic!("{other:?}"),
        };
        let mut n = Normalizer::default();
        let c1 = cost(one(&mut n, result(0.0056)));
        let c2 = cost(one(&mut n, result(0.0983)));
        assert!(
            (c1 - 0.0056).abs() < 1e-9 && (c2 - 0.0927).abs() < 1e-9,
            "{c1} {c2}"
        );

        // processo novo recomeça do zero
        let mut novo = Normalizer::default();
        assert!((cost(one(&mut novo, result(0.0030))) - 0.0030).abs() < 1e-9);

        let AgentEvent::TurnFinished {
            usage, ok, error, ..
        } = one(&mut n, result(0.1))
        else {
            unreachable!()
        };
        assert!(ok && error.is_none());
        assert_eq!(
            usage,
            TurnUsage {
                input_tokens: 4,
                output_tokens: 87,
                cache_read_tokens: 37254,
                cache_creation_tokens: 23392
            }
        );
    }

    #[test]
    fn servidores_mcp_do_init_vao_no_fim_do_turno() {
        let mut n = Normalizer::default();
        n.feed(
            &json!({"type":"system","subtype":"init","session_id":"abc","model":"m",
                "tools":["Bash","mcp__claude_ai_Linear__get_issue","mcp__claude_ai_Linear__save_issue"],
                "mcp_servers":[{"name":"claude.ai Linear","status":"connected"},
                    {"name":"plugin:postman:postman","status":"needs-auth"}]})
            .to_string(),
        );
        let AgentEvent::TurnFinished { mcp_servers, .. } = one(
            &mut n,
            json!({"type":"result","subtype":"success","total_cost_usd":0.1}),
        ) else {
            panic!()
        };
        let got: Vec<_> = mcp_servers
            .unwrap()
            .into_iter()
            .map(|m| (m.name, m.status, m.tools))
            .collect();
        assert_eq!(
            got,
            vec![
                ("claude.ai Linear".into(), "connected".into(), 2),
                ("plugin:postman:postman".into(), "needs-auth".into(), 0),
            ]
        );
    }

    #[test]
    fn resultado_com_erro() {
        let mut n = Normalizer::default();
        let AgentEvent::TurnFinished { ok, error, .. } = one(
            &mut n,
            json!({"type":"result","subtype":"error_max_turns","is_error":true,"total_cost_usd":0.1,"errors":["limite","outro"]}),
        ) else {
            panic!()
        };
        assert!(!ok);
        assert_eq!(error.as_deref(), Some("limite; outro"));
        let AgentEvent::TurnFinished { ok, error, .. } = one(
            &mut n,
            json!({"type":"result","subtype":"success","is_error":true,"result":"API Error: 529","total_cost_usd":0.1}),
        ) else {
            panic!()
        };
        assert!(!ok);
        assert_eq!(error.as_deref(), Some("API Error: 529"));
    }

    #[test]
    fn compactar_e_limpar_mudam_o_contexto() {
        let mut n = Normalizer::default();
        let assistant = |model: &str, input: u64| {
            json!({"type":"assistant","message":{"id":"m","model":model,"content":[],
                "usage":{"input_tokens":input}}})
        };
        let context =
            |n: &mut Normalizer| match one(n, json!({"type":"result","subtype":"success"})) {
                AgentEvent::TurnFinished { context, .. } => context.tokens,
                other => panic!("{other:?}"),
            };
        n.feed(&assistant("claude-haiku-5-5", 900).to_string());
        n.feed(&assistant("<synthetic>", 0).to_string());
        assert_eq!(context(&mut n), Some(900));

        assert_eq!(
            one(
                &mut n,
                json!({"type":"system","subtype":"compact_boundary",
                    "compact_metadata":{"trigger":"manual","pre_tokens":900,"post_tokens":300}})
            ),
            AgentEvent::ContextCompacted {
                automatic: false,
                pre_tokens: Some(900),
                post_tokens: Some(300)
            }
        );
        assert_eq!(context(&mut n), Some(300));

        assert_eq!(
            one(
                &mut n,
                json!({"type":"conversation_reset","trigger":"clear"})
            ),
            AgentEvent::ContextCleared
        );
        assert_eq!(context(&mut n), None);
    }
}
