# `asterion-runtime-grpc`

Calls of gRPC for `std/grpc` (PRG-75, decision 0054), on `h2`, the implementation of HTTP/2 that
hyper uses as well. The full start program has it. The crate knows nothing of messages: it carries
bytes, and `std/proto` reads them.

## What is in it

- **`exports.rs`.** What `std/grpc` calls: the operations of `Grpc`, and those of an open call.
  **`shapes.rs`** has the values of the program that go in and out.
- **`calls.rs`.** The calls that are open, on either side, by their numbers: what comes, what goes, and
  when the time is up.
- **`frames.rs`.** The messages in a body. A message that is too long is refused when its length is
  known.
- **`sending.rs`.** The task that sends the body of a call. It waits for the program and for the other
  side at the same time, so it knows at once when the other side leaves.
- **`server.rs`.** Listening, connections, and calls that arrive.
- **`client.rs`.** Connections to servers, which calls share. A call that finds its connection ended
  goes on another one, because nothing of it was sent.
- **`alive.rs`.** Ends connections whose other side is gone, and those that nobody uses.
- **`status.rs`**, **`times.rs`.** The headers that say how a call ended and how long it may take.

## What callers rely on

- The order of the fields of `Outgoing`, `Arrived`, `Settings`, `Status`, `Link`, and `Server`, and of
  the variants of `Came` and `Code`, is that of `stdlib/src/grpc.ast` and the modules below it.
- An operation of a call whose use ended says that it is over. It never panics, because a task can
  still send while another one ends the call.
- A call ends with the first `end`. Later ones do nothing.

TLS, root certificates, and the keys of servers are those of `asterion-runtime-http` (`client/shared.rs`).

## Tests

`cargo test -p asterion-runtime-grpc`. The tests of whole calls are in
`compiler/crates/asterion-cli/tests/it/services/grpc.rs`.
