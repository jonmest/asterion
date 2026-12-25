# `asterion-runtime-postgres`

The client of Postgres of the runtime library of the native target, on `postgres-protocol` and the
threads of the reactor (PRG-28, PRG-125 to PRG-129, decision 0076). The start program
`asterion-start-plain` does not have it. It uses `asterion-runtime-database`, which has what all
databases have in common, `asterion-runtime-objects`, `asterion-runtime-panics`,
`asterion-runtime-values`, `asterion-runtime-io`, `postgres-protocol` with `bytes` and
`fallible-iterator`, `socket2`, `tokio`, and for TLS `rustls`, `tokio-rustls`, and `ring`.

## What is in it

From the bottom up. Each part uses only those above it in this list, except that `login` makes the
`Connection` of `connection`.

- **`wire/`.** Messages: bytes that came in, and bytes to send. Nothing here waits. `incoming.rs`
  checks the length of a message before anything else sees it.
- **`value/`.** The types of the database, what the server sends in its binary form (`decode.rs`,
  `arrays.rs`, `numeric.rs`), and what goes to it in its text form (`encode.rs`), after a check
  against the type that it asks for.
- **`sql/`.** The words of a statement: which ones are not sent, which leave something behind, and
  where the statements of a file end.
- **`address/`.** An address, as a URL (`url.rs`) or as words (`words.rs`), and what its parameters
  mean (`parameters.rs`).
- **`problems.rs`.** `Case` says which variant of `DatabaseError` a trouble is: that depends on how
  far the statement came and whether it was in a transaction.
- **`login/`.** The hosts of an address, TLS, and the password.
- **`connection/`.** One connection. A piece of `Work` has it alone: a statement (`ask.rs`), rows in
  parts (`cursor.rs`), rows to add (`copy.rs`). `kinds.rs` asks for types that it has not met, and
  `memory.rs` remembers them for the pool.
- **`pool/`.** `places.rs` gives connections out and takes them back, `taken.rs` does a `Work` within
  its limit and stops it on the server, and `care.rs` closes and replaces those that nobody uses.
- **`listening.rs`**, **`migrations.rs`.** Notifications, and changes of the tables.

## What callers rely on

- The order of the fields of `Options` is that of `stdlib/src/database/postgres.ast`.
- No message holds the password or a value of a statement. A new place that makes a message out of
  words of the server passes them through `Case` or `problems::without_values`.
- A work that is dropped in the middle, because its task was cancelled, never leaves a connection
  that somebody else gets.
- `Database::open_rows`, `copy_rows`, `migrate`, and `Listening` have no operation of the language
  yet. Only the tests use them.

## Tests

`cargo test -p asterion-runtime-postgres --target x86_64-unknown-linux-musl` in `compiler/runtime`
needs nothing else: a server that a test plays (`tests/actor.rs`) gives wrong, cut, and random
answers, or none. The tests in `tests/real/` do nothing without a real server. `just check-postgres`
starts Postgres 18 and 15 and PgBouncer in containers of its own, runs all tests with each of them,
and those of whole programs in `compiler/crates/asterion-cli/tests/it/services/postgres/`, and
removes the containers. With a server of your own:

- `ASTERION_TEST_POSTGRES` is its address, as `postgres://postgres:pw@127.0.0.1:5432/postgres?sslmode=disable`.
  Its certificate has to be `src/tests/server.pem`. The tests make and remove schemas and roles
  whose names begin with `asterion_`.
- `ASTERION_TEST_POOLER` is the address of a pooler before the same database.

The certificates are for tests only. `authority.pem` has signed the other two, and its key was
thrown away.
