# ADR 0007: SQLite com `rusqlite` e migrações próprias

Status: aceito

## Contexto
O daemon guarda repositórios, workspaces, sessões e o log de eventos em SQLite (ver `docs/domain-model.md`). Precisa compilar igual em macOS, Linux e Windows, sem exigir banco nem bibliotecas do sistema.

## Opções
- **`sqlx`:** async nativo e migrações embutidas. Mais pesado de compilar, e as consultas verificadas em compilação exigem um banco no build.
- **`rusqlite`:** fino, com o SQLite embutido (`bundled`, que já inclui JSON1). A API é síncrona.

## Decisão
`rusqlite` com a feature `bundled`, atrás de um `Store` síncrono protegido por mutex (WAL ligado). O daemon chama o `Store` por `spawn_blocking`. As consultas são curtas e locais, então o custo é baixo.

Migrações são arquivos `NNNN_nome.sql` em `crates/aidle-store/migrations/`, embutidos no binário e aplicados em ordem, cada um numa transação, com a versão em `PRAGMA user_version`. Só para frente: uma migração publicada nunca é editada. Um banco de versão maior que a conhecida é recusado, para uma versão antiga não corromper dados de uma nova.

## Consequências
- (+) Sem dependência do sistema; build igual nos três SOs. O `bundled` compila o SQLite em C, então o CI precisa de compilador C (já presente nos runners).
- (+) Sem ferramenta externa de migração.
- (−) Código SQL escrito à mão e sem checagem em compilação; os testes de integração cobrem isso.
- (−) A API síncrona obriga o daemon a lembrar do `spawn_blocking`. Se isso virar atrito, o `Store` ganha uma camada async sem mudar o schema.
