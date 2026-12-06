# ADR 0004: AGPL-3.0-or-later

Status: adiado (projeto privado por enquanto; AGPL fica como candidata principal)

## Contexto
Queremos que ninguém possa pegar o projeto e construir um produto fechado por cima.

## Opções
- MIT/Apache-2.0: permissivas, permitem produto fechado. Descartadas.
- GPL-3.0: obriga a abrir derivados distribuídos, mas não cobre uso como serviço de rede.
- **AGPL-3.0:** como o projeto é um daemon com UI acessível pela rede, a cláusula de rede (seção 13) obriga quem oferece uma versão modificada como serviço a publicar o código.
- BSL/SSPL: não são open source segundo a OSI. Descartadas.

## Decisão
AGPL-3.0-or-later, com cabeçalho `SPDX-License-Identifier: AGPL-3.0-or-later` em cada arquivo-fonte.

## Consequências
- (+) Derivados, inclusive SaaS, precisam continuar abertos.
- (−) Algumas empresas evitam AGPL, o que pode reduzir adoção corporativa.
- (−) Contribuições entram sob AGPL. Para oferecer licença comercial dupla ou módulos pagos, é necessário um **CLA** (um DCO não basta, pois não dá direito de relicenciar). Ver [ADR 0005](0005-business-model.md). **Ativar o CLA antes de aceitar contribuições externas.**
- Dependências precisam ser compatíveis com AGPL (MIT, Apache-2.0, BSD são ok).
- Usar o Claude Code como processo externo não torna o projeto derivado dele, mas conferir os termos de uso da CLI antes de distribuir.
