# ADR 0007: SQLite with `rusqlite` and our own migrations

Status: accepted

## Context
The daemon stores repositories, workspaces, sessions and the event log in SQLite (see [domain model](../domain-model.md)). It must build the same way on macOS, Linux and Windows without requiring a database or system libraries.

## Options
- **`sqlx`:** native async and built-in migrations. Heavier to compile, and compile-time checked queries need a database at build time.
- **`rusqlite`:** thin, with SQLite embedded (`bundled`, which already includes JSON1). The API is synchronous.

## Decision
`rusqlite` with the `bundled` feature, behind a synchronous `Store` protected by a mutex (WAL on). The daemon calls the `Store` through `spawn_blocking`. Queries are short and local, so the cost is low.

Migrations are `NNNN_name.sql` files in `crates/aidle-store/migrations/`, embedded in the binary and applied in order, each in a transaction, with the version in `PRAGMA user_version`. Forward only: a published migration is never edited. A database newer than the known version is refused, so an old build cannot corrupt data from a new one.

## Consequences
- (+) No system dependency; same build on all three OSes. `bundled` compiles SQLite from C, so CI needs a C compiler (already on the runners).
- (+) No external migration tool.
- (−) Hand-written SQL without compile-time checking; integration tests cover it.
- (−) The synchronous API forces the daemon to remember `spawn_blocking`. If that becomes friction, the `Store` gets an async layer without changing the schema.
