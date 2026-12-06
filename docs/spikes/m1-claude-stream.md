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
| Pedidos de permissão (permitir e negar) | OK. Via `--permission-prompt-tool stdio` (ver abaixo) |
| Streaming parcial de texto | OK. Com `--include-partial-messages` chegam `stream_event` com `text_delta` |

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

## Permissões (`--permission-prompt-tool stdio`)

Flags: `--permission-prompt-tool stdio --permission-mode manual`. A flag `--permission-prompt-tool` não aparece no `--help`, mas funciona e é a usada pelos SDKs.

1. Antes de rodar a ferramenta, o agente emite no stdout:
   ```json
   {"type":"control_request","request_id":"<uuid>",
    "request":{"subtype":"can_use_tool","tool_name":"Bash","display_name":"Bash",
               "input":{"command":"touch ola.txt","description":"..."},
               "description":"...","permission_suggestions":[ ... ]}}
   ```
2. O agente **bloqueia** até receber, no stdin:
   ```json
   {"type":"control_response","response":{"subtype":"success","request_id":"<uuid>",
    "response":{"behavior":"allow","updatedInput":{ ...input... }}}}
   ```
   ou `{"behavior":"deny","message":"..."}`.
3. Permitir: a ferramenta roda e o `tool_result` volta normalmente. Negar: o `tool_result` vem com `is_error: true` e a `message`, e o agente explica ao usuário que não pôde executar e não insiste. Testado nos dois casos (o arquivo foi ou não foi criado, conforme a decisão).
4. `permission_suggestions` traz opções prontas para a UI ("sempre permitir este comando", "permitir este diretório", "mudar o modo"), que o daemon pode devolver para gravar a regra.

Latência observada entre o `init` e o primeiro pedido: 2 a 6 s (inclui o modelo decidir a chamada).

## Streaming parcial

Com `--include-partial-messages` chegam eventos `stream_event`; os de interesse são `event.delta.type == "text_delta"` com `event.delta.text`. Em um teste curto (contar de 1 a 15) vieram 6 deltas, o primeiro após cerca de 1,4 s, mais a mensagem `assistant` completa no fim. A UI deve montar o texto pelos deltas e substituir pela mensagem final.

## Custo

`result.total_cost_usd` é **acumulado por processo**, não por turno:
- no mesmo processo, o valor do turno 2 foi maior que o do turno 1 nas duas execuções;
- em um processo novo com `--resume`, o valor recomeçou baixo (0,0030 contra 0,0056 do processo anterior).

Regra para o daemon: guardar o último valor por processo e gravar a diferença como custo do turno; ao iniciar um processo novo (inclusive com `--resume`), zerar a linha de base. A conclusão vem de duas execuções, e o custo por turno varia com o cache, então vale revalidar quando o dashboard for implementado.

## Implicações para o design

1. **Um processo por sessão, vivo entre turnos.** O daemon guarda o `session_id` em `sessions.agent_session_id` e usa `--resume` depois de reinício ou crash. A retomada funcionou sem reenviar contexto.
2. **O fim do turno é o `result`**, não o fim do processo. A máquina de estados da sessão (`running`/`idle`) deve se guiar por ele.
3. **Ruído de configuração do usuário** (hooks, MCPs, skills) chega no `init` e nos hooks. `--bare` ou `--setting-sources` podem isolar o ambiente, mas mudam o comportamento que o usuário espera. Decidir no M2 (opção por sessão).
4. **Custo:** acumulado por processo; gravar a diferença (ver seção Custo).
5. **Permissões bloqueiam o agente.** Se o daemon cair ou a UI ficar sem resposta, o agente espera indefinidamente. O daemon precisa persistir pedidos pendentes (`waiting_for_user`), reapresentá-los depois de reconectar e definir política de timeout. Hipótese, ainda não testada: um pedido pendente não sobrevive a reiniciar o processo do agente, e depois do `--resume` o agente refaria a chamada (ver Pendências).
6. **`kill_on_drop`** garante que filhos morrem junto com o daemon, mas isso também significa que reiniciar o daemon mata agentes em andamento. Para sobreviver a reinícios (requisito do ADR 0001) é preciso desacoplar o processo (grupo de processos separado ou supervisor próprio). Fica para o M2.

## Verificações do M2 (Claude Code 2.1.337, macOS)

Feitas ao implementar `crates/aidle-agent`, com um driver em Python e com o teste `real_claude` (`cargo test -p aidle-agent -- --ignored`).

- **Permissão pendente não sobrevive a um reinício.** Matei o processo com um pedido em aberto e retomei com `--resume`: o comando não rodou, e o agente só voltou a pedir (com `request_id` novo) depois de receber uma mensagem. Regra para o daemon: ao retomar, marcar os pedidos antigos como expirados (`permission_resolved` com `decision: expired`) e não tentar respondê-los.
- **"Sempre permitir" funciona.** Devolver `updatedPermissions` com a regra `addRules` sugerida faz o mesmo comando não perguntar de novo no mesmo processo; um comando diferente pergunta. O destino sugerido é `localSettings`, que **gravaria `.claude/settings.local.json` dentro do worktree**; o adapter troca para `session` (vale só enquanto o processo vive). Ainda não testado: se a regra de sessão sobrevive a `--resume` (a suposição é que não).
- **Estado `requires_action`:** `session_state_changed` emite `requires_action` enquanto um pedido de permissão está pendente, e `running` quando ele é respondido. Serve para `waiting_for_user`.
- **Ordem dos eventos de uma ferramenta:** `assistant` com o `tool_use` → `requires_action` → `control_request` → `running` → `user` com o `tool_result`. O `tool_result.content` é texto (ou lista de blocos `text`).
- **`result.usage` é do turno** (tokens de entrada, saída, cache de leitura e de criação); só o `total_cost_usd` é acumulado por processo.
- **Rotas de falha:** `--resume` de um id que não existe faz o processo sair com erro no stderr; o adapter devolve o código e o fim do stderr no evento `Exited`.

## Pendências

- [ ] Comparar com o Agent SDK. A linguagem já está decidida (Rust); a pergunta é se o SDK expõe algo que a CLI não expõe. Até aqui a CLI cobriu todos os requisitos.
- [ ] Rodar o spike e o teste `real_claude` no Linux e no Windows.
- [ ] Ver se uma regra de "sempre permitir" de sessão sobrevive a `--resume`.
- [ ] Isolar hooks, MCPs e skills do usuário por sessão (`--bare` / `--setting-sources`), como opção.
