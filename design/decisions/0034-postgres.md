# 0034 — Postgres Is an Effect on `tokio-postgres`

**Date:** 2026-12-22

**Changed by 0076:** the client stands on `postgres-protocol` now, and no longer on `tokio-postgres`. What is said here about effects, parameters, and rows still holds.

## Context
The first thing most people build is a service with a database behind it. `[PRG-09]` shows how a database is reached: an application effect, and a function that handles it. What was missing is the client.

## Choice
- **Two effects** (`[PRG-28]`), at first both in `std/postgres`, until SQLite came and `Database` moved to `std/database` (`0052-sqlite.md`). Code performs `Database`, which a test handles without a server. `connect` handles it with the system effect `Postgres`, whose operations are functions of the runtime library.
- **A crate `asterion-runtime-postgres`** on `tokio-postgres` `=0.7.19` (MIT OR Apache-2.0), without its default features but with `runtime`, which opens the connections. It may use `asterion-abi`, `asterion-runtime-io`, `asterion-runtime-objects`, `asterion-runtime-panics`, `asterion-runtime-values`, `rustls`, `rustls-native-certs`, `tokio`, and `tokio-rustls`.
- **TLS with the `rustls` that the web client has.** The crate `tokio-postgres-rustls` would bring a reader of certificates for one more check during the login (channel binding). Our 60 lines do without it, because the certificate is always checked.
- **A pool of our own**, about 150 lines on a semaphore of Tokio. A connection whose statement was stopped in the middle is never used again, which a general pool cannot know.
- **Parameters in the text form of Postgres, answers in its binary form.** Postgres reads the text form of every type, so a `String` can stand for a `date` or an enum. Each value is checked against the type that the server asks for first.
- **The client is in the full start program**, `asterion-start`. It had one of its own at first, until decision 0036 made them three.
- **`FromRow` can be derived**, next to `Decode`. A row is not JSON: `Decode` takes a missing field for `None`, and its messages cannot name the types of the database.

## Costs
- The runtime library has 62 more packages from outside in its lock file: 133 instead of 71 (`compiler/ratchet.toml`). Of these, 44 are compiled for Linux; the others are for other systems. Most come with the login (SCRAM: `sha2`, `hmac`, `md-5`, `base64`, `rand`, `stringprep`) and with `futures-util`. None contains C, and all have licences that `compiler/deny.toml` allows.
- `asterion-start` is 790,656 bytes larger.
- Programs on JavaScript cannot use it, and the compiler says so.

## What we did not choose
- **`sqlx`.** It checks queries against a running database while it compiles, which is a macro for Rust code. The rest of it is a driver and a pool with more packages.
- **A client in Asterion on `Net`.** It would work on both targets, but the login with SCRAM, TLS, and the reading of binary values are a protocol that others maintain already.
- **`deadpool-postgres` or `bb8`.** More packages for what a semaphore and a list do.
- **An effect with a function as an argument for transactions.** Operations take values. `transaction` is a function that handles `Database` for its body instead, so its statements go to its connection.

## Reconsider if
- Answers get too large for the memory. They are read whole now.
