# `asterion-runtime-http`

Web servers and the client of the runtime library of the native target, on hyper and the threads
of the reactor (decisions 0029 and 0030). Only HTTP/1.1 without TLS so far. It uses `asterion-abi`,
`asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-fibers`,
`asterion-runtime-panics`, `asterion-runtime-tasks`, `asterion-runtime-io`, `http-body-util`,
`hyper`, `libc` (for the numbers of the errors of the system in `problems.rs`), and `tokio`.

## What is in it

- **`server.rs` and `server/`.** Web servers (PRG-18): listening, taking requests in order, and
  stopping (`servers.rs`); a request that arrives, with its body whole or kept to be read in parts
  (`arrived.rs`); the answers, whole or a status and headers whose body follows in parts
  (`answers.rs`); the request that a task of a server answers, which the tasks that it starts know
  too (`requests.rs`); and a client that goes away before its answer is whole, which cancels the
  task of its request function so that its `defer` expressions run (`gone.rs`).
- **`client.rs`.** Requests to web servers, whose answers are read in parts (PRG-19). Each request
  has a connection of its own.
- **`streams.rs` and `writers.rs`.** Bodies that the program reads in parts, and bodies in parts
  that it writes. A part waits until the other side took the one before.
- **`outgoing.rs`.** The bodies that a server or the client sends.
- **`shapes.rs`.** The values of `std/http` that the runtime library reads and makes.
- **`problems.rs`.** What went wrong with a request or a server, as `HttpProblem` says, with the
  messages of Node.
- **`io.rs`.** TCP connections of Tokio as hyper reads and writes them.
- **`timer.rs`.** The clock of Tokio for hyper, which needs one for the time limits of a
  connection.
- **`kept.rs`.** The bytes that a reader of a stream gave back (PRG-24), kept by the number of the
  stream outside of the objects of the program.

## What callers rely on

- Servers, streams, and writers have numbers that are never used again, so that one that was
  closed is always noticed.
- The work runs on the threads of the reactor of `asterion-runtime-io`; a task that waits for it is
  put aside, so other tasks run.

## `unsafe`

Two blocks in `io.rs`, which let Tokio fill the buffers of hyper.

## Tests

From `compiler/runtime`: `cargo test -p asterion-runtime-http --target x86_64-unknown-linux-musl`.
The servers and the client are tested through programs, from `compiler/`, with
`cargo nextest run -p asterion-cli conformance::web`.
