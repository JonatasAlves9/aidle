# API local do daemon

Implementação em `crates/aidle-daemon/src/api/`. Os formatos (corpos e respostas) são os DTOs de `dto.rs`, com tipos TypeScript gerados em `ui/src/api/generated/`. JSON em camelCase; tempos em epoch ms.

## Acesso

- O daemon escuta só em `127.0.0.1` (porta 7433, ou `AIDLE_PORT`).
- Na primeira execução grava um token em `<dados>/token` (`~/.aidle/token`, 0600 em Unix; no Windows herda a ACL da pasta do usuário).
- Tudo, menos `GET /health`, exige `Authorization: Bearer <token>`. No WebSocket o navegador não manda cabeçalhos, então vale também `?token=`.
- `Host` precisa ser de loopback (contra DNS rebinding). `Origin`, quando presente, precisa ser **a do próprio endereço chamado** (`http(s)://<Host>`; a UI chega assim pelo proxy do Vite) ser a do app desktop (`tauri://localhost`, ou `http://tauri.localhost` no Windows), ou estar em `AIDLE_ALLOWED_ORIGINS` (lista separada por vírgulas). As duas últimas recebem CORS, e o token continua obrigatório. Outra página em `localhost` é recusada: a API roda comandos na máquina.
- Em desenvolvimento, o proxy do Vite lê o token do arquivo e injeta o cabeçalho: a UI chama `/api/...` sem conhecer o token. Quem alcançar o servidor do Vite usa a API, então não o exponha na rede.

Erros: `{"error": {"code", "message"}}` com `400 invalid`, `401 unauthorized`, `403 forbidden`, `404 not_found`, `409 conflict`, `500 git|internal` e `503 agent_unavailable`.

## Rotas

| Método e caminho | Corpo | Resposta |
|---|---|---|
| `GET /health` | | `{status, version}` |
| `GET /snapshot` | | `SnapshotDto`: repositórios, workspaces e sessões não arquivados, mais `lastEventId` |
| `GET /repositories` | | `RepositoryDto[]` |
| `POST /repositories` | `{path}` (absoluto; qualquer pasta dentro do repositório) | `201 RepositoryDto` |
| `GET /repositories/{id}` | | `RepositoryDto` |
| `PATCH /repositories/{id}` | `RepositoryPatchBody` (ausente mantém, `null` apaga o script) | `RepositoryDto` |
| `DELETE /repositories/{id}` | | `204`; `409` se houver workspaces, mesmo arquivados |
| `GET /repositories/{id}/branches` | | `string[]`: branches locais e remotas |
| `GET /history` | | `WorkspaceHistoryDto[]`: workspaces arquivados, o mais recente primeiro, com PRs e uso por sessão |
| `GET /routines` | | `RoutineDto[]`, cada uma com a última execução |
| `POST /routines` | `RoutineBody` | `201 RoutineDto` |
| `PATCH /routines/{id}` | `RoutineBody` (o formulário inteiro; sem `allowedRules`, mantém as regras) | `RoutineDto` |
| `DELETE /routines/{id}` | | `204`; os workspaces criados ficam |
| `POST /routines/{id}/run` | | `202 RoutineRunDto`; `409` se a execução anterior ainda trabalha ou espera você |
| `GET /routines/{id}/runs` | | `RoutineRunDto[]`: as 30 mais recentes |
| `GET /workspaces?repositoryId=&includeArchived=` | | `WorkspaceDto[]` |
| `POST /workspaces` | `{repositoryId, name?, baseBranch?, branch?}` | `202 WorkspaceDto` (`creating`) |
| `GET /workspaces/{id}` | | `WorkspaceDto` |
| `PATCH /workspaces/{id}` | `{status}` | `WorkspaceDto` |
| `POST /workspaces/{id}/retry-setup` | | `202 WorkspaceDto`; só se `failed` |
| `POST /workspaces/{id}/continue` | | `ContinueResponse`: depois do merge, branch nova no mesmo worktree |
| `POST /workspaces/{id}/archive` | `{force?}` (opcional) | `{workspace, warning}`; `409` com alterações não commitadas e sem `force` |
| `GET /editors` | | `EditorDto[]`: editores instalados nesta máquina, mais o gerenciador de arquivos |
| `POST /workspaces/{id}/open` | `OpenWorkspaceBody` | abre o worktree no editor (só os ids de `GET /editors`) |
| `GET /workspaces/{id}/changes` | | `ChangeDto[]`: tudo que difere da base, commitado ou não, mais os arquivos novos |
| `GET /workspaces/{id}/diff?path=` | | `FileDiffDto`: diff unificado de um arquivo |
| `GET /workspaces/{id}/files` | | `string[]`: arquivos do worktree (os ignorados pelo git ficam de fora) |
| `GET /workspaces/{id}/file?path=` | | `FileContentDto`: texto, imagem em base64, ou só o tamanho se binário |
| `GET /workspaces/{id}/artifacts` | | `ArtifactDto[]`: o que está em `.context/` (menos os anexos), do mais recente ao mais antigo |
| `POST /workspaces/{id}/attachments?name=` | os bytes do arquivo (até 10 MB) | `201 AttachmentDto`: o caminho em `.context/attachments/`, para citar na mensagem |
| `GET /workspaces/{id}/pr` | | `PullRequestStatusDto`: o PR, o que falta commitar e enviar, ou `unavailable` com o motivo |
| `POST /workspaces/{id}/pr` | `{title, body?, draft?}` | `201`; commita o pendente com o título, faz push e abre o PR |
| `POST /workspaces/{id}/pr/push` | `{message}` | commita o pendente e faz push para o PR |
| `POST /workspaces/{id}/pr/merge` | `{method: squash\|merge\|rebase, headOid}` | merge no GitHub; a branch fica |
| `GET /workspaces/{id}/setup-log` | | `{log}`: saída do setup rodado na criação, ou `null` |
| `GET /workspaces/{id}/terminals` | | `TerminalDto[]` |
| `POST /workspaces/{id}/terminals` | `{kind: shell\|setup\|run, cols?, rows?}` | `201 TerminalDto`; `setup` e `run` substituem o anterior; `409` sem o script |
| `DELETE /terminals/{id}` | | `204`; encerra o processo e esquece o terminal |
| `POST /terminals/{id}/stop` | | `204`; Ctrl+C, e mata depois de 3 s |
| `GET /workspaces/{id}/sessions` | | `SessionDto[]` |
| `POST /workspaces/{id}/sessions` | `{model?, effort?, permissionMode?, title?}` | `201 SessionDto` |
| `DELETE /sessions/{id}` | | `204`; encerra o agente e apaga a conversa |
| `GET /sessions/{id}` | | `SessionDto` (com `costUsd` e `pendingPermissions`) |
| `PATCH /sessions/{id}` | `{model?, effort?, permissionMode?, title?}` | `SessionDto`; modelo, esforço e modo mudam a qualquer momento, inclusive durante um turno |
| `POST /sessions/{id}/messages` | `{text}` | `202`; `409` se há um turno em andamento |
| `POST /sessions/{id}/cancel` | | `204` (idempotente) |
| `POST /sessions/{id}/permissions/{requestId}` | `{decision: allow\|deny\|always, message?, answers?}` | `204`; `404` se o pedido não está mais ativo |
| `GET /sessions/{id}/events?afterId=&limit=` | | `SessionEventDto[]` (padrão 500, máximo 2000) |

Arquivar remove o worktree e **mantém a branch**.

**Anexos:** o nome é reduzido ao último componente, cada anexo ganha uma pasta própria, e `.context/attachments/` tem um `.gitignore` que ignora tudo. Se o repositório tiver um link simbólico nesse caminho, o envio é recusado (`409`). Acima do limite, `413`.

**Leitura do worktree:** as cinco rotas são somente leitura e respondem `409` se o workspace não tem worktree. `path` é relativo à raiz; caminhos que saem dela (inclusive por link simbólico) são recusados com `400`. A comparação é com o ponto onde a branch saiu da base (`merge-base`), e `.context/` não conta como mudança. Diffs e textos são cortados em 400 KB (`truncated`), imagens acima de 5 MB não são enviadas, e a lista de artifacts para em 200.

**Perguntas do agente** (`AskUserQuestion`) chegam como `permission_request`; responda com `allow` e `answers`, um objeto `texto da pergunta → resposta` (várias opções separadas por `", "`). **Planos** (`ExitPlanMode`) também: `allow` aprova, e o agente sai do modo `plan`, o que a sessão passa a refletir (`session.updated`).

**Esforço** (`effort`) é `low`, `medium`, `high`, `xhigh` ou `max`; vazio usa o padrão do Claude Code.

As mensagens de erro são em inglês, porque a UI as mostra como vêm.

## WebSocket

`GET /ws?token=…&lastEventId=…`. Só o daemon envia (`ServerMessage`); comandos vão por REST.

| `type` | Conteúdo | Gravado? |
|---|---|---|
| `hello` | `lastEventId`: maior id de evento no banco. Sempre a primeira mensagem | |
| `workspace.updated` | `workspace` inteiro (inclui o progresso do setup) | não |
| `session.updated` | `session` inteira (estado, modelo, custo, pendências) | não |
| `session.event` | `event` (tipos e payloads em [domain-model.md](domain-model.md#eventos-de-sessão)) | sim |
| `session.delta` | `sessionId`, `text`: pedaço de resposta em streaming | não |
| `routines.changed` | rotinas ou execuções mudaram: buscar `/routines` de novo | não |
| `resync` | o cliente perdeu mensagens: refazer o snapshot | |

**Primeira carga:** abrir o WebSocket, esperar o `hello`, então buscar `/snapshot` e o histórico das sessões abertas. Eventos que chegarem por dois caminhos se reconhecem pelo `id`.

**Reconexão:** abrir com `lastEventId=<último visto>`; os eventos de sessão gravados depois dele são reenviados (até 5000, senão vem `resync`). Como `*.updated` não é gravado, buscar `/snapshot` de novo.

**Streaming:** montar o texto pelos `session.delta` e substituí-lo pelo `assistant_message` quando ele chegar.

## Pull requests

Falam com o GitHub pelo `gh` (ADR 0006), que precisa estar instalado e logado; o `git push` usa as credenciais do usuário. `.context/` nunca entra num commit, e não há `--force`.

Publicar é recusado (`409`) enquanto o agente está no meio de um turno ou se o worktree saiu da branch do workspace. Erros do GitHub vêm como `502` com a mensagem do `gh`. O merge só acontece se o último commit do PR ainda for `headOid`.

O status do workspace acompanha **mudanças** de estado do PR: um PR aberto (mesmo um criado pelo agente) move `backlog`/`in_progress` para `review`; um merge move para `done`. O daemon descobre mudanças quando alguém consulta `GET .../pr` e, em segundo plano, a cada 5 minutos (`AIDLE_PR_CHECK_SECS`; `0` desliga, e o mínimo é 60 s), o que chega à UI como `workspace.updated`.

A conferência em segundo plano é econômica com o `gh`: só entram workspaces prontos, não arquivados, com PR ligado e ainda `open` (sem nenhum, nada é chamado); cada rodada faz um `gh auth status` e um `gh pr view <n> --json state` por PR, um de cada vez, com 2 s entre eles. Ela não descobre PRs novos (isso continua com `GET .../pr`). A falha num PR não impede os outros; se nada der certo (sem `gh`, sem login, sem rede), a espera dobra até 8x o intervalo, e o log só avisa quando o problema muda e quando volta a funcionar.

**Continue:** só com o PR do workspace `merged`, sem agente trabalhando e sem alterações não commitadas (`409`). Busca a base no `origin`, cria `<branch>-v1` (depois `-v2`, …) a partir de `origin/<base>`, que passa a ser a base do workspace, desvincula o PR e volta o status para `in_progress`. A branch antiga fica; se ela tiver commits que não entraram no PR, `warning` avisa.

## Rotinas

Um prompt com horário (`HH:MM` local e dias da semana, 0 = segunda). Cada execução cria um workspace (`<rotina>-MMDD-HHMM`) e uma sessão comuns e manda o prompt; confirmar é responder no chat. Sem repositório, o workspace sai de um repositório vazio em `<dados>/Routines`, registrado como `Routines` no primeiro uso. Um repositório usado por uma rotina não pode ser removido (`409`).

- **Agendador:** compara o relógio a cada 20 s. O que venceu com o computador desligado ou dormindo roda **uma vez** quando o daemon volta a olhar, marcado com `late`. O daemon precisa estar no ar.
- **Modos:** `confirm` usa a permissão `ask` e instrui o agente a só ler, propor e esperar; `auto` usa `accept-edits`. A espera do `confirm` é uma instrução: o que as suas configurações do Claude Code já permitem não pede permissão.
- **Permitir sempre:** numa conversa de rotina, a regra também é guardada na rotina e passada às próximas execuções (`--settings`).
- **Sem nada a fazer:** se a resposta do primeiro turno termina em `[nothing-to-do]` e nenhum arquivo mudou, o workspace é arquivado, a branch é apagada e a resposta fica no histórico da rotina.
- **Sobreposição:** enquanto a execução anterior trabalha ou espera uma permissão, a próxima não começa e o motivo fica no histórico.

## Terminais

`GET /terminals/{id}/ws` (aceita `?token=`, como o `/ws`). Cada terminal é um PTY no worktree: `shell` é o shell do usuário como login shell; `setup` e `run` rodam o script do repositório, com as variáveis `AIDLE_*` e `PORT`. Ao conectar, o daemon manda o fim da saída (até 200 KB) e segue ao vivo em **quadros binários**; o fim do processo vem como texto `{"type":"exit","code":0}`. O cliente manda `TerminalInput`: `{"type":"input","data":"…"}` ou `{"type":"resize","cols":…,"rows":…}`.

Terminais ficam só na memória do daemon: reiniciá-lo encerra todos. São no máximo 12 por workspace, e arquivar o workspace fecha os dele.

## Limitações conhecidas

- Terminais só foram testados em Unix; o ConPTY do Windows ainda não foi validado.

- Pedidos de permissão não têm timeout: o agente espera até a resposta, um cancelamento ou o fim do processo.
- Reiniciar o daemon encerra os agentes. A conversa continua com `--resume` na próxima mensagem.
- Uma segunda instância na **mesma porta** falha ao subir. Duas instâncias em portas diferentes sobre o mesmo diretório de dados não são detectadas.
- Sem limite de agentes simultâneos. Um processo `claude` fica vivo por sessão usada, até ser cancelado, arquivado ou o daemon sair.
