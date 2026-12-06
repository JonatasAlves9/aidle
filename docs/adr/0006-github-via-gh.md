# ADR 0006: GitHub pelo `gh`, atrás de uma interface

Status: aceito (para o uso atual, projeto privado e um único usuário). Revisitar antes de abrir o código.

## Contexto
O Aidle precisa criar PR, ler checks e revisores e vincular o PR ao workspace. O usuário não quer configurar nada antes de usar. Opções:

| Opção | Configuração prévia | Observações |
|---|---|---|
| `gh` CLI | Ter o `gh` instalado e logado | Zero registro de app. O token vive no chaveiro do `gh`. |
| GitHub App próprio + device flow | O mantenedor registra o app uma vez; o usuário só clica em "Sign in" | Melhor experiência para um produto público. Permissões finas, mas o app precisa ser instalado na conta ou organização, e org pode exigir aprovação. Forks precisam do próprio app. |
| Emprestar o `client_id` de outra ferramenta (`gh`, VS Code) | Nenhuma | Frágil e contra os termos do GitHub. Descartado. |

## Decisão
1. **Usar o `gh`** para tudo que fala com o GitHub: `gh auth status`, `gh pr create`, `gh pr view --json`, `gh pr checks`, `gh pr merge`. Sem registrar app e sem guardar token no Aidle.
2. **O login pode ser feito pela interface.** O daemon executa `gh auth login --web`, lê o código de uso único que o `gh` imprime, mostra na tela do Aidle e espera a autorização no navegador. **Hipótese não validada:** o `gh` pode não imprimir o código de forma legível sem um terminal interativo. Validar num spike antes de construir. Plano B: a tela mostra o comando `gh auth login` para colar no terminal e detecta o login sozinha.
3. **Atrás de uma interface `GitHost`** no daemon (autenticação, criar PR, ler PR e checks, merge). Hoje a implementação é o `gh`. Quando o projeto for público, entra uma implementação com GitHub App e device flow, sem mudar o resto.
4. **Se o `gh` não estiver instalado**, a tela de contas mostra como instalar e desabilita as ações de PR. O resto do Aidle funciona.
5. `git push` e `clone` continuam pelo `git` do sistema, com as credenciais que o usuário já tem.

## Consequências
- Nenhum segredo nem `client_id` no repositório.
- O Aidle depende de uma ferramenta externa e do formato da saída dela. Usar sempre `--json` onde existir, e fixar a versão mínima do `gh` na documentação.
- Windows e Linux dependem do `gh` estar no `PATH` do daemon. Se o daemon rodar como serviço, o `PATH` dele pode ser diferente do terminal do usuário.
