# Spike M1: controlar o Claude Code via `stream-json`

Código: [`spikes/claude-stream`](../../spikes/claude-stream) (Rust, tokio). Rodar com `cargo run` (precisa do `claude` no PATH e autenticado). Testado com Claude Code 2.1.337, macOS.

## Resultado

| Item do roadmap | Resultado |
|---|---|
| Streaming de eventos | OK. JSON por linha no stdout, normalizável para `AgentEvent` |
| Multi-turno no mesmo processo | OK. Manter o stdin aberto e enviar uma mensagem por linha |
| Cancelamento | OK. `kill` encerra em milissegundos (testado no meio de um turno) |
| Retomada de sessão | OK. Processo novo com `--resume <session_id>` lembra o contexto e mantém o mesmo `session_id` |
| Uso de tokens e custo | OK. O evento `result` traz `total_cost_usd` e `usage` |
| **Pedidos de permissão** | **Não validado.** O spike roda com `--permission-mode dontAsk` |

## Protocolo observado

Comando:

```
claude -p --input-format stream-json --output-format stream-json --verbose \
       --permission-mode dontAsk [--resume <session_id>]
```

- **Entrada (stdin):** uma linha por mensagem: `{"type":"user","message":{"role":"user","content":"..."}}`. Fechar o stdin encerra a sessão depois do turno.
- **Saída (stdout):** eventos, um por linha:
  - `system/init`: traz `session_id`, `model`, `tools`, `mcp_servers`. Só aparece depois da primeira mensagem do usuário.
  - `system/hook_started` e `hook_response`: hooks de SessionStart do usuário (ruído para o daemon).
  - `system/session_state_changed`: `running` e outros estados.
  - `assistant`: blocos `text` e `tool_use`, com `usage`.
  - `user`: blocos `tool_result`.
  - `rate_limit_event`.
  - `result` (`success` ou erro): fim do turno, com custo e `usage`.
- `--verbose` é obrigatório com `stream-json` na saída.
- O `init` leva cerca de 0,7 s após a primeira mensagem (com os hooks e MCPs do usuário carregando).

## Implicações para o design

1. **Um processo por sessão, vivo entre turnos.** O daemon guarda o `session_id` em `sessions.agent_session_id` e usa `--resume` depois de reinício ou crash. A retomada funcionou sem reenviar contexto.
2. **O fim do turno é o `result`**, não o fim do processo. A máquina de estados da sessão (`running`/`idle`) deve se guiar por ele.
3. **Ruído de configuração do usuário** (hooks, MCPs, skills) chega no `init` e nos hooks. `--bare` ou `--setting-sources` podem isolar o ambiente, mas mudam o comportamento que o usuário espera. Decidir no M2 (opção por sessão).
4. **Custo:** `result.total_cost_usd` alimenta o dashboard de custo, mas ainda não confirmei se o valor é acumulado na sessão ou por turno. Verificar antes de somar.
5. **`kill_on_drop`** garante que filhos morrem junto com o daemon, mas isso também significa que reiniciar o daemon mata agentes em andamento. Para sobreviver a reinícios (requisito do ADR 0001) é preciso desacoplar o processo (grupo de processos separado ou supervisor próprio). Fica para o M2.

## Pendências do M1

- [ ] **Permissões:** testar `--permission-prompts host` e o `--permission-prompt-tool` (MCP) para o daemon receber o pedido, mostrar na UI e responder. É a parte mais arriscada que falta.
- [ ] Confirmar se `total_cost_usd` é acumulado ou por turno.
- [ ] Testar `--include-partial-messages` para streaming de texto token a token.
- [ ] Comparar com o Agent SDK (a decisão de linguagem já está fechada em Rust, então a pergunta agora é só se o SDK expõe algo que a CLI não expõe, principalmente permissões).
- [ ] Rodar o spike no Linux e no Windows (CI do M0).
