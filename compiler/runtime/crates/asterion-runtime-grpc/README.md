# `asterion-runtime-grpc`

Calls of gRPC for `std/net/grpc` (PRG-75, decisions 0054 and 0089), on `h2`, the implementation of HTTP/2 that
hyper uses as well. The full start program has it. The crate knows nothing of messages: it carries
bytes, and `std/encoding/proto` reads them.

## What is in it

- **`exports/`.** What `std/net/grpc` calls: `operations.rs` has the operations of `Grpc` and those of
  an open call, and `answering.rs` calls the function of the program that answers a call, which a panic or a
  client that leaves ends alone. **`shapes.rs`** has the values of the program that go in and out.
- **`calls/`.** The calls that are open, and what comes and goes on them.
  - **`calls/open.rs`.** A call on either side, and when its time is up.
  - **`calls/coming.rs`.** The task that takes what comes on a call from the connection, and the
    messages that wait until the program wants them. The other side gets room for more when it does.
  - **`calls/frames.rs`.** The messages in a body, kept as the chunks that HTTP/2 gave, and copied
    once into the array of the program. A message that is sent is framed in one buffer. A message
    that is too long is refused when its length is known.
  - **`calls/sending.rs`.** The task that sends the body of a call. It waits for the program and for the
    other side at the same time, so it knows at once when the other side leaves.
  - **`calls/untaken.rs`.** The answers whose clients take nothing, one of which ends when a call finds no place.
- **`server.rs`.** Listening, connections, and calls that arrive. A connection shares the texts of
  its address and its client's name with all its calls, and cancels the task that answers a call
  through the shared cancellation slot when the client leaves.
- **`client/opening.rs`.** How a call begins. One that finds its connection ended goes on another one, because nothing of it was
  sent. **`client/connections.rs`** has the connections, which calls share: who gets a place, who waits, and when
  another one is made. What the calls on a connection know of each other is in `Together` of `asterion-runtime-http`, as
  for requests.
- **`alive.rs`.** Ends connections whose other side is gone, which the system or a question of HTTP/2
  finds out, and those that nobody uses.
- **`ending.rs`.** The end of the servers when the system asks the program to stop (PRG-237).
- **`status.rs`**, **`times.rs`.** The headers that say how a call ended and how long it may take;
  messages that are constants are shared, and common status codes have static header values.

## What callers rely on

- The order of the fields of `Outgoing`, `Arrived`, `Settings`, `Status`, `Link`, and `Server`, and of
  the variants of `Came` and `Code`, is that of the modules in `stdlib/src/net/grpc/`.
- An operation of a call whose use ended says that it is over. It never panics, because a task can
  still send while another one ends the call.
- A call ends with the first `end`. Later ones do nothing.

TLS, root certificates, and the keys of servers are those of `asterion-runtime-http` (`client/shared.rs`).

## Tests

`cargo test -p asterion-runtime-grpc`. The tests of whole calls are in
`compiler/crates/asterion-cli/tests/it/services/grpc.rs`.
