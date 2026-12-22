# 0052 — SQLite Is the Second Database Behind the Same Effect

**Date:** 2026-12-22

## Context
Many programs want a database and no server: a tool, a small service, a test that runs real SQL. Decision 0034 said that `Database`, `Query`, and the rows move to a module that both share when a second database comes.

## Choice
- **`std/database` has everything that is not about connecting:** queries, rows, transactions, migrations, and failures (`[PRG-28]`). `std/postgres` and `std/sqlite` only have `connect` and their options, so a function that asks a database does not say which one.
- **SQLite follows the rules of Postgres where they differ and the program would notice.** A transaction whose statement failed keeps nothing. A broken rule has the name that Postgres would give it. A new table is `strict`. So a test on SQLite in memory finds more of the mistakes that the server would find.
- **`rusqlite` `=0.44.0` (MIT) with SQLite 3.55.0 (public domain) built in.** It is the client that most Rust programs with SQLite use. It brings 5 packages that were not there: `rusqlite`, `libsqlite3-sys`, `hashlink`, `foldhash`, and `fallible-streaming-iterator` (168 instead of 163, `compiler/ratchet.toml`). Our own binding would be a few hundred lines of `unsafe`.
- **Two crates.** `asterion-runtime-database` has what both clients need: values, failures, transactions with savepoints, and the operations. It may use what `asterion-runtime-postgres` used, without its client and TLS. `asterion-runtime-sqlite` may use it, `asterion-runtime-io`, `asterion-runtime-objects`, `asterion-runtime-panics`, `asterion-runtime-tasks`, `asterion-runtime-values`, `rusqlite`, and `tokio`. The one for Postgres became 400 lines smaller.
- **The headers of musl that SQLite needs are in the repository** (`compiler/runtime/musl/`): 35 small files, from the same package as those that `with-musl.sh` gets for Kafka. So whoever builds the runtime library needs a C compiler, as before for `ring`, and no network, no `clang`, and no package for musl. The headers of this computer are not enough: they are those of another C library, whose functions musl does not have.
- **One connection writes, and the writers of a program wait in a line.** SQLite lets one writer in. Without a line, each would try again and again, and an unlucky one runs out of time. `begin immediate` takes the place at once, because a transaction that first reads and then writes could otherwise fail in the middle.
- **`wal`, `synchronous = full`, `foreign_keys`, no `trusted_schema`.** With `normal`, writing is faster, but the last transactions can be gone after a power failure, and nobody expects that of a transaction that was kept.
- **`Migrating` is a kind of transaction** and not a setting of `migrate`: in Postgres it takes the lock among programs, and in SQLite it checks references at the end. With them checked meanwhile, the usual way to change a table (make it anew, copy, drop, rename) deletes the rows of other tables that refer to it with `on delete cascade`.
- **A database in memory needs no effect of the system.** Nobody outside can see it, and a test has no effects. Its functions keep the thread, because code whose type does not say that it waits cannot be put aside.

## Costs
- `asterion-start` is about 1.9 MB larger, 9.4 MB instead of 7.5. The plain one stays as it is.
- The runtime library takes about 20 seconds longer to build the first time.
- C runs in the process of the program, as with `ring`. `just advisories` looks for known problems.
- SQLite has no type for times, exact numbers, UUIDs, and arrays. They are text, which SQLite sorts and compares as text.

## What we did not choose
- **A type that is stored as Postgres names it, such as `timestamptz`.** Without `strict`, SQLite takes these names and then keeps whatever comes, and turns `12.50` into a floating-point number.
- **`libsql`, `turso`.** One needs a fork of SQLite, and the other says of itself that it is not ready.
- **Several connections to one database in memory.** They fail instead of waiting for each other.

## Reconsider if
- Programs need functions of their own in SQL, or extensions.
- Answers get too large for the memory. They are read whole now, as those of Postgres.
