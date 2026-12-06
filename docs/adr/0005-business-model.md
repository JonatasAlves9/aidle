# ADR 0005: Modelo de negócio e licenciamento para versões pagas

Status: adiado (projeto privado por enquanto; revisitar antes de abrir o código ou aceitar contribuições externas)

## Contexto
Queremos (1) impedir que terceiros façam um produto fechado por cima do Aidle e (2) manter a possibilidade de vender versões ou planos pagos, ao estilo Obsidian ou Excalidraw+.

Referências e o que cada uma realmente faz:
- **Obsidian:** código fechado. Cobra por serviços (Sync, Publish) e licença comercial. Não impede cópias porque não há código aberto para copiar.
- **Excalidraw:** núcleo MIT. Cobra pelo serviço hospedado (Excalidraw+). Qualquer um pode fechar um fork, e o negócio sobrevive pela marca e pelo serviço.
- **Grafana, GitLab, Sentry:** núcleo copyleft ou source-available, mais módulos pagos.

O requisito (1) elimina o modelo do Excalidraw (MIT). O (2) exige que o autor possa licenciar o código de outras formas.

## Decisão proposta

**AGPL-3.0-or-later no núcleo + CLA para contribuidores + receita por serviços e módulos próprios.**

1. **Núcleo (daemon, UI, desktop, MCP):** AGPL. Gratuito, sem limite artificial para uso local.
2. **CLA (não DCO):** contribuidores concedem ao projeto uma licença ampla, com direito de relicenciar, mantendo a titularidade do próprio código. Isso preserva a opção de licença comercial dupla e de incluir contribuições em módulos pagos. Usar o CLA Assistant no GitHub. Aceitar contribuições externas só depois do CLA ativo.
3. **Pago, por ordem de encaixe natural:**
   - **Aidle Relay / Remote:** acesso remoto seguro ao daemon sem configurar túnel ou TLS (o equivalente ao Obsidian Sync).
   - **Aidle Sync:** sincronizar configurações, histórico de sessões e preferências entre máquinas.
   - **Aidle Cloud Workspaces:** workspaces em VMs ou containers hospedados.
   - **Team:** workspaces e sessões compartilhados, SSO, auditoria, controle de custo.
   - **Licença comercial** (não-AGPL) para empresas que não podem usar AGPL.
   - Suporte e SLA.
4. **Código pago separado:** módulos proprietários ficam em repositório ou diretório à parte, escritos por nós (ou por contribuidores sob CLA), ligados ao núcleo por pontos de extensão (plugins, API pública). O núcleo nunca depende deles.
5. **Marca:** "Aidle" e o logo registrados/protegidos por uma política de marca. Forks AGPL são permitidos, mas não podem usar o nome nem se passar pelo produto oficial.

## O que isso garante e o que não garante
- Garante: quem distribuir ou hospedar uma versão modificada precisa publicar o código sob AGPL, então ninguém faz um fork fechado. Você, como titular dos direitos, pode vender licença comercial e manter módulos fechados.
- Não impede: alguém hospedar o Aidle AGPL e concorrer com seu serviço pago (com o código aberto). A defesa é marca, conveniência, qualidade do serviço e os módulos que só você oferece.
- Risco: a AGPL e o CLA desestimulam parte dos contribuidores. Mitigar com um CLA curto e legível e com um compromisso público de que o núcleo continua AGPL.

## Alternativas descartadas
- **MIT/Apache + serviço (Excalidraw):** permite forks fechados, contra o requisito 1.
- **Código fechado (Obsidian):** contra o objetivo de ser open source.
- **BSL/SSPL/Elastic License:** protegem melhor contra concorrentes em nuvem, mas não são open source pela OSI, o que afasta a comunidade.

## Pendências
- Redigir o CLA e ativar o CLA Assistant (antes da primeira contribuição externa).
- Definir a política de marca.
- Registrar o nome "Aidle" (domínio, GitHub org, crates.io, npm, busca de marca) antes do M0.
- Revisão jurídica da combinação AGPL + CLA + módulos proprietários antes do primeiro plano pago.
- Pontos de extensão no daemon entram no M5 (plugins e MCP).
