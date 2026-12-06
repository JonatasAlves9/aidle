# Protótipo de UI

Protótipo clicável em `ui/`, só com dados falsos (`ui/src/mock/data.ts`). Serve para decidir *como o Aidle deve funcionar e parecer* antes de construir o backend. Nada aqui fala com o daemon.

```sh
cd ui && pnpm install && pnpm dev     # http://localhost:5173
```

Deep links: `#/` (Overview), `#/workspace/<nome>` (ex.: `#/workspace/lisbon`) e `#/settings/<seção>` (ex.: `#/settings/git`, `#/settings/repo:billing`). `?theme=light` força o tema claro.

## O que o protótipo permite experimentar

| Fluxo | Onde |
|---|---|
| Ver o que precisa de você agora | Overview → "Needs you" |
| Permitir ou negar um comando do agente (inclusive "sempre permitir") | Overview ou card no chat |
| Ver o agente continuar: tool call, resultado, resposta em streaming, custo subindo | depois de permitir |
| Comentar uma linha do diff e enviar os comentários ao agente | workspace → Changes (painel direito) |
| Ver artifacts do agente (relatórios, páginas, imagens) e abrir um preview | painel direito → Artifacts |
| Navegar nos arquivos do repositório, com os alterados marcados M/A | painel direito → All files |
| Filtrar arquivos por caminho; pedir uma revisão ao agente | ícone de busca e botão Review |
| Criar PR (botão dividido, com PR em rascunho e copiar branch) | topo do painel direito |
| Acompanhar o PR: aba "PR #n" com checks (expansíveis), revisores, status de merge, descrição e commits; fazer o merge | aba PR ao lado das sessões; `denver`, `zagreb`, `bergen` |
| Ver o CI do PR terminar check por check depois de criar o PR | criar PR em qualquer workspace com mudanças |
| Rodar os scripts Setup/Run do repositório; abrir vários terminais; redimensionar | dock no pé do painel direito |
| Criar workspace (3 passos de setup) e retomar um setup que falhou | botão "New workspace" / `tallinn` |
| Iniciar a primeira sessão de um workspace vazio | `kyoto` |
| Criar outra sessão no mesmo workspace (botão "+" ao lado das abas) | qualquer workspace pronto |
| Trocar status, abrir PR, trocar modelo e modo de permissão | cabeçalho e composer |
| Tema escuro e claro, tablet e celular | rodapé da sidebar, redimensionar |

## Configurações

Ícone de engrenagem no rodapé da sidebar (ou `⌘,`). Tela cheia, no formato do Conductor: botão Back, busca no menu e grupos **Personal** (General, Account, Usage, Appearance, Keyboard shortcuts, Default models, Artifacts, Git), **Agents & environment** (Agents, Environment, MCP), **Repositories** (uma página por repositório: base branch, setup, run e arquivos a copiar) e **More** (Advanced). As configurações ficam no `localStorage`.

**Têm efeito no protótipo:** tecla de envio (Enter ou ⌘Enter), modelo e modo de permissão padrão das sessões novas, prefixo de branch e base branch ao criar workspace, comando de Setup e Run no dock, tema, reduzir movimento, conta do GitHub (sem login, "Create PR" vira "Connect GitHub to create a PR"), teste do som de conclusão, Usage (calculado das sessões), reset.

**Só são guardadas, sem efeito ainda:** comportamento de follow-up, notificações, ordenar workspaces à mão, converter texto longo, manter o computador acordado, PRs como rascunho, apagar a branch depois do merge, limite de agentes, variáveis de ambiente, servidores MCP, nível de log, pasta de artifacts. O login do GitHub é simulado (código fixo, nada é enviado); o fluxo real é o descrito no ADR 0006 e ainda precisa do spike do `gh auth login --web`.

## Decisões de design

- **Estilo:** `data-terminal`, escuro por padrão, com variante clara. Toda seleção (aba, item de navegação, modo) é uma linha de 1 px na cor de destaque, do tamanho do rótulo. A cor de destaque nunca é mais que isso. Números levam sinal no texto, não cor.
- **Painel direito (inspirado no Conductor):** coluna de altura total. No topo, "Create PR" (botão dividido). Em cima, abas Artifacts / All files / Changes e o botão Review; embaixo, o dock com Setup / Run / Terminal e "+" para novos terminais, com alça para redimensionar e botão de recolher. Desvio deliberado: a aba selecionada usa a linha de 1 px do estilo, não o pill preenchido do Conductor. Em telas estreitas, o alternador Chat / Changes / Terminal mostra uma parte por vez.
- **Pull request (inspirado no Conductor):** o PR vira uma aba ao lado das sessões, com título, +linhas, resumo dos checks, tabela Branch / Review / Checks / Merge, descrição recolhível e atividade (commits). O topo do painel direito troca "Create PR" por `#n` e o resumo dos checks (texto colorido, sem faixa preenchida). Checks opcionais não bloqueiam o merge. O botão Merge só aparece quando os checks obrigatórios passam.
- **Shell:** sidebar com rótulos de 264 px (o estilo sorteou uma barra de ícones, mas a navegação do Aidle são os workspaces, que precisam de nome, repositório e estado visíveis). A sidebar nomeia o produto e o escopo (filtro de repositório).
- **Tipografia:** Public Sans no texto e JetBrains Mono em números e identificadores (branches, caminhos, comandos, custo). Fontes empacotadas com `@fontsource` (funcionam offline, necessário num app local).
- **Elemento só do Aidle:** a faixa **Parallel runs** do Overview, uma linha do tempo por workspace com o que cada agente fez nos últimos 47 minutos (trabalhando, esperando por você, parado).
- **Pergunta de cada tela:** Overview responde "o que precisa de mim agora?". O workspace responde "o que o agente fez e o que preciso decidir?".
- **O comando de um pedido de permissão nunca é truncado.** Quem aprova precisa ler tudo.
- **Tool calls são linhas simples**, sem moldura. Só o pedido de permissão ganha card, para ser a coisa mais importante da conversa.
- **Consistência dos dados:** custos, contagens e totais são calculados a partir das mesmas linhas, com asserções no console (`mock/data.ts`).
- **Idioma:** a interface está em inglês, como seria numa ferramenta open source. Trocar é uma decisão de produto (e de i18n), não técnica.

## Decisões de escopo

- **Project (vários repositórios) fica para a V2.** A UI só tem Repositório → Workspace → Sessão. Isso só afeta o filtro de repositório da sidebar e a criação de workspace.
- **Um workspace tem várias sessões.** Cada sessão tem seu modelo, modo de permissão e custo.

## Verificação

`inspect.mjs --app` (skill de design): 0 FAIL em Overview e nos 9 workspaces, nos três tamanhos (1440, 768, 390). Restam avisos:

- `ragged-row` e `panel-void` no painel direito: o dock (terminal) tem espaço vazio embaixo por natureza, e a coluna de cima e o dock têm alturas diferentes por desenho.
- `tiny-text`: o estilo define texto de dados em 12 px e código de diff em 12 px. É uma ferramenta densa e de sessões longas.
- `blank-gap` / `hero-void` em conversas curtas (`zagreb`, `bergen`). Faz parte de ter pouca coisa para mostrar.
- Uso de mono em dezenas de pontos: é a "cara" escolhida (identificadores e figuras em mono).

## O que NÃO foi validado

- Acessibilidade além do básico (rótulos, foco, contraste medido pelo inspetor). Falta teste com leitor de tela e navegação só por teclado.
- Desempenho com dezenas de sessões em streaming. A UI de verdade precisa virtualizar o chat e o diff.
- O comportamento real do daemon: latência, reconexão, pedidos de permissão pendentes depois de um reinício (ver `docs/spikes/m1-claude-stream.md`).
- Windows e Linux: só foi testada em Chrome no macOS.

## Para o backend (o que a UI já pede)

- Lista de workspaces com estado do agente e do worktree, e eventos em tempo real (`workspace.updated`, `session.event`).
- Eventos de sessão normalizados: mensagem, tool call (com saída), pedido de permissão (com `permission_suggestions`), uso e custo.
- Responder permissão: permitir uma vez, negar, ou aplicar a regra sugerida.
- Diff por workspace contra a branch base, comentários por linha e envio ao agente.
- Criar workspace com progresso por etapa e retomar um setup que falhou.
- Custo por sessão e por workspace (lembrando: `total_cost_usd` é acumulado por processo).
