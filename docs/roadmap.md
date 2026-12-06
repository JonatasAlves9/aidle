# Roadmap

Escopo fixo no início: Claude Code como único agente, daemon + UI web, Tauri como shell, Mac/Linux/Windows.

## M0: Fundação
- Monorepo (daemon, `ui/`, `desktop/`), CI nos três SOs, lint e testes.
- CONTRIBUTING. Licença e cabeçalhos SPDX ficam para quando a licença for definida (ADR 0004/0005).
- Definir nome e domínio.
- **Pronto quando:** CI verde em macOS, Linux e Windows com "hello world" do daemon.
- **Estado:** monorepo, daemon com `/health` (teste de integração), UI com checagem do daemon e workflow de CI criados. Fmt, clippy, testes, lint e build passam **no macOS**. O CI em si ainda **não rodou**: falta repositório remoto. Linux e Windows continuam sem validação. Shell Tauri e nome/domínio ficam pendentes (Tauri entra no M4).

## M1: Spike de agente (reduz o maior risco)
- Rodar Claude Code por `stream-json` e comparar com o Agent SDK.
- Validar: streaming, retomada de sessão, cancelamento, pedidos de permissão, uso de tokens.
- Decidir Rust versus Node para o daemon (ADR 0003).
- **Pronto quando:** um script conversa com o Claude Code num worktree e retoma a sessão depois de matar o processo.

## M2: Núcleo local (MVP técnico)
- Store SQLite e migrações. *(feito: `crates/aidle-store`, ADR 0007)*
- Registrar repositório, criar e arquivar workspace (worktree, copy files, setup script). *(feito: `crates/aidle-git` e o serviço de workspaces no daemon)*
- Criar sessão e conversar com o Claude Code (streaming para a UI). *(feito: `crates/aidle-agent` e o serviço de sessões no daemon)*
- API REST + WS, token local. *(feito: [api.md](api.md))*
- UI mínima: sidebar, chat, criar workspace. *(a fazer: o protótipo ainda usa dados falsos)*
- **Pronto quando:** dá para abrir dois workspaces, rodar dois agentes em paralelo e ver o progresso ao vivo.
- **Estado:** o daemon faz isso pela API (verificado no macOS com o `claude` real, pelo proxy do Vite). Falta a UI. CI ainda não validou Linux e Windows para o código do M2.

## M3: Fluxo de trabalho completo
- Terminal por workspace (PTY, xterm.js) e script `run` com porta alocada.
- Diff contra a branch alvo e comentários inline enviados ao agente.
- Status e seções na sidebar, notificações quando o agente termina ou pede input.
- Permissões do agente na UI (aprovar/negar).
- Agentes sobreviverem ao reinício do daemon (processo desacoplado ou supervisor). No M2 o reinício encerra os agentes, e a conversa continua com `--resume`.
- Responder perguntas do agente (`AskUserQuestion`) pela API e pela UI.
- `aidle.json` versionado no repositório sobrescrevendo a configuração do banco.
- **Pronto quando:** dá para ir de "criar workspace" até "mudança revisada" sem sair do app.

## M4: GitHub e empacotamento
- Criar PR, ver CI e vincular PR ao workspace (via `gh`, atrás da interface `GitHost`; ver ADR 0006).
- Tela de contas: estado do login no `gh` e login pela interface (antes, spike para validar que o código do `gh auth login --web` dá para ler).
- Shell Tauri: tray, notificações nativas, auto-update, instaladores (.dmg, .msi, .AppImage/.deb).
- Daemon como serviço de usuário.
- **Pronto quando:** release público v0.1 instalável nos três SOs.

## M5: Orquestração
- MCP server do daemon (criar workspace e sessão, esperar, ler mensagens).
- Agente "maestro" delegando tarefas a outros workspaces.
- Busca em conversas, atalhos e command palette.

## M6: Acesso remoto e endurecimento
- Acesso remoto com TLS e tokens por dispositivo.
- Sandbox opcional (macOS, Linux, container).
- Dashboard de custo e tokens.

## Depois
- Mais agentes (Codex, Gemini CLI, OpenCode) via `AgentAdapter`.
- Projects multi-repo, artifacts HTML inline, integrações Linear/Jira/Notion.
- Plugins.

## Riscos a acompanhar
| Risco | Mitigação |
|---|---|
| Mudanças na CLI do Claude Code | Adapter fino, testes de contrato, travar versões testadas |
| Windows (PTY, caminhos longos, sandbox) | CI no Windows desde M0, sandbox por container primeiro |
| Estado entre worktrees (portas, node_modules, DB) | Porta por workspace, scripts de setup, docs de boas práticas |
| UI lenta com muitas sessões em streaming | Virtualização, throttling de eventos, só renderizar sessão visível |
