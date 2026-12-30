# `asterion-runtime-sqlite`

SQLite in the runtime library of the native target, on `rusqlite` and the threads of Tokio for work
that blocks (PRG-70, decision 0052). The start program `asterion-start-plain` does not have it. It
uses `asterion-runtime-database`, `asterion-runtime-objects`, `asterion-runtime-values`,
`asterion-runtime-panics`, `asterion-runtime-io`, `asterion-runtime-tasks`, `rusqlite`, and `tokio`.

SQLite is C, and `libsqlite3-sys` compiles it with the headers in `compiler/runtime/musl/` and the
settings in `compiler/runtime/.cargo/config.toml`.

## What is in it

- **`pool.rs`.** One connection that writes and several that read. A connection goes back when both
  the task and the thread that works for it are done with it, so also after a cancelled task.
- **`link.rs`.** One connection: its settings, the time limit, running a statement, and beginning and
  ending a transaction. Before a connection is used again, what is left of a transaction is taken
  back.
- **`tables.rs`.** Which statements may read or make a table, that a new table is `strict`, and the
  references that lead nowhere after a migration.
- **`values.rs`.** The values of `std/database` in the five types of SQLite.
- **`problems.rs`, `failures.rs`.** The variants of `DatabaseError` for the codes of SQLite, and the
  names of broken rules, which are read from its messages.
- **`settings.rs`.** The options of the program.

## What callers rely on

- The order of the fields of `Options` is that of `stdlib/src/database/sqlite.ast`.
- `close` moves the log of the database into its file before it returns, if no thread works any more.
- A statement stops within about a thousand steps of SQLite after its time is up or its task was
  cancelled.

## Tests

`cargo test -p asterion-runtime-sqlite --target x86_64-unknown-linux-musl` in `compiler/runtime` tests
values and the reading of statements. Whole programs are `tests/conformance/native/PRG_70_sqlite.ast`
and `compiler/crates/asterion-cli/tests/it/services/sqlite.rs`.
