# desktop/

O app desktop: um shell [Tauri](https://tauri.app) fino em volta da UI web (ADR 0002). Sem lógica de negócio. Validado só no macOS.

## Gerar o app

Precisa de Rust 1.90 ou mais novo, Node, pnpm e, no macOS, as ferramentas do Xcode.

```sh
cd desktop
pnpm install
pnpm build     # compila a UI e o daemon, e monta o pacote
```

O resultado fica em `src-tauri/target/release/bundle/macos/Aidle.app`; copie para `/Applications`. `pnpm dev` abre o app sem empacotar. A assinatura é local (ad hoc), sem notarização: serve para a sua máquina, não para distribuir. Como ela muda a cada build, o macOS pode pedir de novo a permissão de acesso a pastas como Documentos.

## O que o shell faz

- **Daemon:** vai dentro do pacote. Ao abrir, o app usa o que já estiver na porta 7433 ou sobe o seu, separado do app: fechar a janela não mata agentes nem terminais.
- **Atualização:** se o daemon que o app subiu é de uma versão anterior, ele é trocado, a não ser que haja um agente trabalhando (a troca fica para a próxima abertura, e a UI avisa quais agentes a seguram).
- **PATH:** um app aberto pelo Finder não enxerga `claude` nem `gh`, então o daemon recebe o PATH do seu shell de login.
- **Token:** o shell lê `~/.aidle/token` e entrega à UI. O daemon aceita a origem da WebView com CORS (ver [api.md](../docs/api.md)).
- **Notificações:** a UI pede e o shell mostra (a WebView não tem a API do navegador). Na primeira, o macOS pergunta se o Aidle pode notificar. Os sons são da UI.
- **Sistema:** seletor de pastas nativo ao adicionar um repositório, links no navegador padrão e barra de título no tema da UI.

Arquivos do daemon: `~/.aidle/daemon.log` (saída) e `~/.aidle/daemon.json` (o PID e a versão que o app subiu). Para parar o daemon: `kill $(lsof -ti tcp:7433 -sTCP:LISTEN)`.

`AIDLE_PORT`, `AIDLE_DATA_DIR` e `AIDLE_WORKSPACES_DIR` valem também para o app.

## Falta (M4)

Ícone na barra de menus, auto-update, instaladores assinados e validação em Windows e Linux.

## Versões

O shell é um workspace Cargo à parte, para o CI e o `cargo test` da raiz não precisarem das bibliotecas de interface. O `tauri-plugin-dialog` está preso em 2.8 porque o 2.9 pede Rust 1.94.
