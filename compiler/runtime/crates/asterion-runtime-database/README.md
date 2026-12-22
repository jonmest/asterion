# `asterion-runtime-database`

What the clients of all databases have in common in the runtime library of the native target
(PRG-28, PRG-70, decision 0052). `asterion-runtime-postgres` and `asterion-runtime-sqlite` are on top
of it. It uses `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`,
`asterion-runtime-panics`, `asterion-runtime-io`, and `tokio`.

## What is in it

- **`operations.rs`.** The operations that the effects `Postgres` and `Sqlite` have in common, and the
  databases and transactions that are open, by their numbers. A client implements `Database`. The
  operations that end with `_here` keep the thread, for a database in memory.
- **`sessions.rs`.** Transactions on a `Line`, which is a connection in use. One that is dropped
  without a commit is taken back. One inside another is a savepoint, and holds the turn of the outer
  one while it is open. After a statement that failed, nothing else runs until the savepoint around
  it was taken back, for every database, as Postgres does it.
- **`values.rs`, `times.rs`.** `Value`, `Query`, and `Rows` of `std/database` as Rust values and as
  objects, and moments as dates.
- **`problems.rs`.** The variants of `DatabaseError`.

## What callers rely on

- The order of the variants of `Value`, `DatabaseError`, `Constraint`, and `Isolation`, and of the
  fields of `Query` and `Rows`, is that of `stdlib/src/database.ast` and
  `stdlib/src/database/types.ast`.
- `finish` does not wait, so it works in a `defer` of a task that was cancelled.

## Tests

`cargo test -p asterion-runtime-database --target x86_64-unknown-linux-musl` in `compiler/runtime`
tests the values. Transactions are tested with the two clients.
