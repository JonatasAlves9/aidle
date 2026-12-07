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
| Registrar um repositório (caminho absoluto; no app desktop, pelo seletor de pastas) | Overview vazio, "New workspace" sem repositórios, ou Settings → Add repository |
| Criar workspace (nome e branch opcionais, base escolhida numa lista) e acompanhar o setup; retomar o que falhou | "New workspace" |
| Conversar, com resposta em streaming e tool calls (saída recolhida) | workspace |
| Parar o agente | botão Stop |
| Escolher modelo (com busca) e esforço | seletor no canto do campo de mensagem |
| Ligar o modo Plan (⇧Tab), Accept edits ou Auto (o Claude Code aprova sozinho o que considera seguro); sem nenhum, o agente pergunta antes de agir | "+" do campo de mensagem |
| Anexar arquivos e imagens (até 10 MB cada): "+", ⌘U, colar ou arrastar | campo de mensagem |
| Ver os servidores MCP do Claude Code, o status e quantas ferramentas cada um tem (como estavam no início do último turno) | ícone de blocos no campo de mensagem |
| Ver o contexto ocupado, tokens e custo da sessão, limites de 5h e 7d da conta e o tipo de login | anel do campo de mensagem, que abre o painel acima dele (atualiza ao fim de cada turno) |
| Liberar contexto: resumir a conversa (`/compact`) ou começar do zero (`/clear`) | a coluna Context desse painel |
| Permitir uma vez, negar, ou permitir a regra sugerida até o fim da sessão | cartão no chat, ou Overview → "Needs you" |
| Aprovar um plano (a sessão sai do modo Plan) ou mandar continuar planejando | cartão no chat |
| Responder perguntas do agente (uma ou várias opções, ou texto livre) | cartão no chat |
| Várias sessões por workspace, cada uma com modelo, modo e custo | botão "+" ao lado das abas |
| Excluir uma sessão (com confirmação se tiver conversa) | "×" na aba |
| Ver o diff contra a branch base (arquivos começam recolhidos), filtrar e marcar como "Viewed" (a marca cai se o arquivo mudar) | painel direito → Changes |
| Comentar linhas do diff e mandar os comentários ao agente, ou pedir uma revisão | painel direito → Changes e "Review" |
| Navegar pelos arquivos do worktree; um clique abre numa aba provisória (itálico) e o duplo clique a fixa, configurável em General (markdown e HTML com alternância para o código; código com cores) | painel direito → All files e Artifacts |
| Terminal de verdade no worktree (vários), com o seu shell | dock embaixo do painel direito |
| Rodar o script `run` (com `$PORT` do workspace) e parar; rodar o setup de novo e ver a saída | dock → Run e Setup |
| Criar o pull request (ou rascunho) e enviar mudanças novas pedindo ao Claude; ver checks, revisores e commits, e fazer o merge | topo do painel direito e aba "PR #n" |
| Depois do merge, seguir no mesmo worktree numa branch nova (o campo de mensagem ganha um anexo avisando o agente) ou arquivar | faixa do PR → Continue e Finish |
| Ver o que foi finalizado ou arquivado: data, sessões, tokens e custo; ao finalizar, tela de sucesso | sidebar → Finished |
| Abrir o worktree num editor instalado; o escolhido no menu vira o padrão | botão no cabeçalho do workspace |
| Mudar o status do workspace; arquivar (com confirmação extra se houver alterações não commitadas) | cabeçalho do workspace |
| Ouvir um som e receber uma notificação quando um agente termina ou precisa de você (sons diferentes; interromper um turno não avisa) | Settings → General |
| Scripts de setup, run e archive, arquivos a copiar, base branch; remover repositório | Settings → repositório |
| Recolher a sidebar (⌘B) e o painel direito (⌥⌘B); a escolha é lembrada | ícones de painel na barra do topo |
| Voltar e avançar entre as telas (⌘[ e ⌘]) | setas na barra do topo |

## Como se mantém em dia

`ui/src/state/sync.ts` abre o WebSocket, espera o `hello`, busca `/snapshot` e o histórico das sessões abertas, e só então aplica o que chegou no meio tempo. Se a conexão cair, a UI avisa, tenta de novo e refaz o mesmo caminho. `state/server.ts` espelha os dados do daemon; `state/chat.ts` transforma os eventos gravados nas linhas do chat. Os tipos vêm de `ui/src/api/generated/`.

Preferências (abas provisórias, editor padrão, tecla de envio, modelo e modo padrão, tema, movimento, painel de uso aberto, notificações e sons) ficam no `localStorage`. O resto fica no daemon.

## Decisões de design

- **Avisos saem da UI** (`state/alerts.ts`), a partir dos eventos ao vivo: com a janela fechada não há aviso. O som toca sempre; a notificação é omitida se o workspace em questão já está na tela. Os sons são sintetizados, sem arquivos.
- **Estilo:** `data-terminal`, escuro por padrão, com variante clara. Toda seleção (aba, item de navegação, modo) é uma linha de 1 px na cor de destaque, do tamanho do rótulo. A cor de destaque nunca é mais que isso. Cores além dessas só para identificar tipo de arquivo, sintaxe e estado no git.
- **Shell:** sidebar com rótulos de 264 px. A navegação do Aidle são os workspaces, que precisam de nome, repositório e estado visíveis.
- **Tipografia:** Public Sans no texto e JetBrains Mono em números e identificadores. Fontes empacotadas com `@fontsource` (funcionam offline).
- **Pergunta de cada tela:** Overview responde "o que precisa de mim agora?". O workspace responde "o que o agente fez e o que preciso decidir?".
- **O comando de um pedido de permissão nunca é truncado.** Quem aprova precisa ler tudo.
- **Tool calls são linhas simples**, sem moldura. Só o pedido de permissão ganha card.
- **O texto do agente é markdown** (`react-markdown`, sem HTML embutido). Imagens viram links: carregadas sozinhas, poderiam vazar dados pela URL.
- **HTML do agente não é confiável:** é mostrado num `iframe` sem scripts e com uma CSP que não deixa carregar nada de fora.
- **O painel direito se atualiza sozinho** quando uma ferramenta termina, o turno muda ou a janela ganha foco; há também o botão de atualizar. Comentários ainda não enviados ficam só na memória da aba.
- **A barra do topo é a barra de título:** uma linha de 44 px por coluna (navegação, título do workspace, faixa do PR), que arrasta a janela no app. No macOS os botões da janela ficam sobre ela. Recolher o painel direito só o esconde: os terminais continuam ligados.
- **Create PR e o envio de mudanças são pedidos ao Claude:** um clique manda a mensagem com as instruções em anexo, e ele escreve título e descrição, commita, envia e abre o PR (no modo Ask, pedindo permissão para cada comando). "Add instructions first" deixa o pedido no campo de mensagem para completar antes. O merge pede confirmação e diz para onde vai.
- **Telas estreitas** (até 1100 px) mostram um alternador entre Chat e "Changes & files".
- **Nada falso na tela:** o que o daemon ainda não faz não aparece.
- **Idioma:** a interface e as mensagens de erro do daemon estão em inglês.

## O que veio do protótipo e ainda não voltou

O protótipo clicável (dados falsos) está no histórico, no commit `d99a466`. Voltam quando o daemon tiver o backend:

- **M4:** tela da conta do GitHub (hoje o login é o do `gh`, feito no terminal).
- **Sem milestone:** a faixa "Parallel runs" do Overview (precisa de um histórico de estados que o daemon não grava; no lugar há "Agents at work") e as configurações que não tinham efeito (variáveis de ambiente, MCP, limite de agentes etc.).

O CSS dessas telas continua em `ui/src/index.css`.

## Limitações

- O chat não é virtualizado: conversas muito longas podem ficar lentas.
- Testada em Chromium no macOS. Windows e Linux continuam sem validação, e não há testes automatizados da UI.
