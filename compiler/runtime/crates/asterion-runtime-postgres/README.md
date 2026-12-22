# `asterion-runtime-postgres`

The client of Postgres of the runtime library of the native target, on `tokio-postgres` and the
threads of the reactor (PRG-28, decision 0034). The start program
`asterion-start-plain` does not have it. It uses `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`,
`asterion-runtime-panics`, `asterion-runtime-io`, `tokio-postgres`, `tokio`, and for TLS `rustls`,
`tokio-rustls`, and `rustls-native-certs`.

## What is in it

- **`operations.rs`.** The operations of the effect `Postgres`: what comes from the program and goes
  back to it, and the pools and transactions that are open, by their numbers.
- **`settings.rs`.** The options of the program. TLS is off only with `sslmode=disable`.
- **`pool.rs`.** The connections to one database. A connection goes back when what took it is
  dropped, so also after a failure and when a task is cancelled.
- **`link.rs`.** One connection: the statements it has prepared, the time limit, and what to do
  before the next statement of a transaction. A connection whose statement was stopped in the
  middle is given up: the server is told to stop, and the connection is closed.
- **`sessions.rs`.** Transactions. One that is dropped without a commit is taken back. One inside
  another is a savepoint, and holds the turn of the outer one while it is open.
- **`value.rs` and `value/`.** The values of `std/postgres` (`Value`, `Rows`) as Rust values and as
  objects, what the server sends in its binary form (`decode.rs`), and what goes to the server in its
  text form, after a check against the type that it asks for (`encode.rs`, `times.rs`).
- **`problems.rs`.** The variants of `DatabaseError` for the codes of Postgres.
- **`tls.rs`.** TLS with rustls, with the root certificates of the system or of `SSL_CERT_FILE`.

## What callers rely on

- The order of the variants of `Value`, `DatabaseError`, `Constraint`, and `Isolation`, and of the
  fields of `Options`, `Query`, and `Rows`, is that of `stdlib/src/postgres.ast`.
- No message holds the address of the database, because it can have a password in it.
- `finish` does not wait, so it works in a `defer` of a task that was cancelled.

## Tests

`cargo test -p asterion-runtime-postgres --target x86_64-unknown-linux-musl` in `compiler/runtime`
tests reading and writing values. Whole programs run in `compiler/crates/asterion-cli/tests/it/services/postgres/programs.rs`,
against a server that the test plays, and against a real one if `ASTERION_TEST_POSTGRES` holds its
address, such as `postgres://postgres:pw@127.0.0.1:5432/postgres?sslmode=disable`.
