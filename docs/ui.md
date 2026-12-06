# UI

React + Vite em `ui/`, falando com o daemon pela [API local](api.md). Precisa dos dois processos:

```sh
cargo run -p aidle-daemon          # num terminal
cd ui && pnpm install && pnpm dev  # noutro: http://localhost:5173
```

Deep links: `#/` (Overview), `#/workspace/<id>` e `#/settings/<seção>`. `?theme=light` força o tema claro.

## O que dá para fazer

| Fluxo | Onde |
|---|---|
| Registrar um repositório (caminho absoluto) | Overview vazio, "New workspace" sem repositórios, ou Settings → Add repository |
| Criar workspace (nome, base e branch opcionais) e acompanhar o setup; retomar o que falhou | "New workspace" |
| Conversar, com resposta em streaming e tool calls (saída recolhida) | workspace |
| Parar o agente | botão Stop |
| Permitir uma vez, negar, ou permitir a regra sugerida até o fim da sessão | cartão no chat, ou Overview → "Needs you" |
| Aprovar um plano (modo Plan) | cartão no chat |
| Várias sessões por workspace, cada uma com modelo, modo e custo | botão "+" ao lado das abas |
| Mudar o status do workspace; arquivar (com confirmação extra se houver alterações não commitadas) | cabeçalho do workspace |
| Scripts de setup e archive, arquivos a copiar, base branch; remover repositório | Settings → repositório |

## Como se mantém em dia

`ui/src/state/sync.ts` abre o WebSocket, espera o `hello`, busca `/snapshot` e o histórico das sessões abertas, e só então aplica o que chegou no meio tempo. Se a conexão cair, a UI avisa, tenta de novo e refaz o mesmo caminho. `state/server.ts` espelha os dados do daemon; `state/chat.ts` transforma os eventos gravados nas linhas do chat. Os tipos vêm de `ui/src/api/generated/`.

Preferências (tecla de envio, modelo e modo padrão, tema, movimento) ficam no `localStorage`. O resto fica no daemon.

## Decisões de design

- **Estilo:** `data-terminal`, escuro por padrão, com variante clara. Toda seleção (aba, item de navegação, modo) é uma linha de 1 px na cor de destaque, do tamanho do rótulo. A cor de destaque nunca é mais que isso.
- **Shell:** sidebar com rótulos de 264 px. A navegação do Aidle são os workspaces, que precisam de nome, repositório e estado visíveis.
- **Tipografia:** Public Sans no texto e JetBrains Mono em números e identificadores. Fontes empacotadas com `@fontsource` (funcionam offline).
- **Pergunta de cada tela:** Overview responde "o que precisa de mim agora?". O workspace responde "o que o agente fez e o que preciso decidir?".
- **O comando de um pedido de permissão nunca é truncado.** Quem aprova precisa ler tudo.
- **Tool calls são linhas simples**, sem moldura. Só o pedido de permissão ganha card.
- **Nada falso na tela:** o que o daemon ainda não faz não aparece.
- **Idioma:** a interface está em inglês. As mensagens de erro do daemon ainda estão em português.

## O que veio do protótipo e ainda não voltou

O protótipo clicável (dados falsos) está no histórico, no commit `d99a466`. Voltam quando o daemon tiver o backend:

- **M3:** painel direito com Artifacts / All files / Changes, comentários no diff, dock com Setup / Run / Terminal, e o alternador Chat / Changes / Terminal nas telas estreitas.
- **M4:** pull request (criar, aba com checks e merge) e conta do GitHub.
- **Sem milestone:** a faixa "Parallel runs" do Overview (precisa de um histórico de estados que o daemon não grava; no lugar há "Agents at work") e as configurações que não tinham efeito (notificações, variáveis de ambiente, MCP, limite de agentes etc.).

O CSS dessas telas continua em `ui/src/index.css`.

## Limitações

- Perguntas do agente (`AskUserQuestion`) não podem ser respondidas pelo formulário: a UI oferece dispensar e responder em texto. **Não testado com o agente real**, assim como a aprovação de plano.
- O chat formata só código e negrito, não markdown completo, e não é virtualizado.
- A base branch é digitada: a API ainda não lista as branches.
- Parar o agente no meio de uma resposta apaga o texto parcial, que não é gravado.
- Testada em Chromium no macOS. Windows e Linux continuam sem validação, e não há testes automatizados da UI.
