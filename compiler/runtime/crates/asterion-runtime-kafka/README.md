# `asterion-runtime-kafka`

The client of Kafka of the runtime library of the native target, on `rdkafka` and the C library
`librdkafka` under it (PRG-31, decision 0036). Only the start program `asterion-start-kafka` has
it. It uses `asterion-abi`, `asterion-runtime-objects`,
`asterion-runtime-values`, `asterion-runtime-panics`, `asterion-runtime-io`, `rdkafka`, and `tokio`.

## What is in it

- **`operations.rs`.** The operations of the effect `Kafka`: what comes from the program and goes back
  to it. **`open.rs`** has the clients and members that are open, by their numbers.
- **`settings.rs`.** The options and the group of the program as settings of `librdkafka`. TLS is off
  only with `plaintext://`. The root certificates are those of `SSL_CERT_FILE`, of `SSL_CERT_DIR`, or
  of the usual places of the system.
- **`client.rs`.** Asking the servers once, and sending messages: acknowledged by every replica, and
  kept once also when they are sent again.
- **`reports.rs`.** What `librdkafka` says on its own: which messages are kept, and problems of
  connections. Its log ends here.
- **`member/`.** A member of a group. `membership.rs` is what the program has of it, and `shared.rs`
  what its thread does. The messages of each partition wait in a queue of `librdkafka` (`queue.rs`),
  and the program takes them from there without waiting. `lines.rs` says which partition gives the
  next message: at most one message of a partition is being handled, which keeps their order.
  `notes.rs` is what the servers do not know yet: it is sent until they take it, and while it is
  late, no new message begins. `starts.rs` gives a group that wants the newest messages its first
  places, before it reads. `stalls.rs` finds a damaged batch that `librdkafka` asks for again and
  again. `watcher.rs` is what `librdkafka` calls.
- **`blocking.rs`.** Calls that block, on threads that may.
- **`messages.rs`.** `Message`, `Place`, and `Received` of `std/kafka` as Rust values and as objects.
- **`native.rs`.** Headers, lists of partitions, and names, read from the memory of `librdkafka`
  itself. `rdkafka` panics for a name that is not UTF-8, and anyone may send one.
- **`problems.rs`.** The variants of `KafkaError` for the errors of `librdkafka`.

## What callers rely on

- The order of the variants of `KafkaError`, `Login`, and `Start`, and of the fields of `Options`,
  `Group`, `Message`, `Header`, `Place`, and `Received`, is that of `stdlib/src/kafka.ast`.
- A message is told as done only after `done`, and never before an earlier one of its partition.
- A message that `next` took and whose task was cancelled before it got it is given again.
- `leave` waits, also in a `defer` of a task that was cancelled, but not longer than 15 seconds.

## Heads-up when changing it

- **Most of `librdkafka` blocks.** Making a client, asking for topics, and dropping a client wait for
  the network or for other threads. They belong into `blocking::run` or on the thread of a member.
  Without waiting go sending, telling the servers what is done, and asking the queue of a partition
  with a limit of zero.
- **The thread of a member never stops asking for events.** A partition that goes to another member is remembered (`Going`) and let go in a later
  turn, because the servers must hear what is done of it before.
- **It calls back from its own threads.** The function that hears of new messages in a queue runs
  while the queue is locked, so it takes no lock of ours. `Watcher::error` can run while the state
  of the member is locked, so the problem has a lock of its own.
- **The last use of a consumer ends on the thread of its member**, because dropping it leaves the
  group. Nothing else may keep it.
- **A member leaves by `unsubscribe` first, and is dropped then.** `librdkafka` 2.16.0 does not tell the
  servers that a member without partitions ends (its pull request 5613, decision 0036).
- **`auto.offset.reset` stays `earliest`.** `latest` loses messages after a crash.
- **`retry.backoff.ms` stays a second.** With the usual tenth, a note that is repeated after a broken
  connection breaks the new one as well, again and again, for up to 18 seconds in our tests.
- **A partition gets its queue before it is assigned.** Later, its first messages could already be
  in the queue that all partitions share.

## Tests

The crate compiles C, so its commands run through `with-musl.sh`, and `just lint` and `just test`
leave it out. `just check-kafka` builds the start program and runs everything about Kafka. In
`compiler/runtime`, only the tests of this crate:

```text
./with-musl.sh x86_64 cargo test -p asterion-runtime-kafka \
    --target x86_64-unknown-linux-musl --target-dir target/kafka
```

They send and read messages with the server that `librdkafka` plays for tests. Whole programs run in
`compiler/crates/asterion-cli/tests/it/services/kafka/programs.rs`, against a server that the test plays, and
against a real one if `ASTERION_TEST_KAFKA` holds its address, such as `plaintext://127.0.0.1:9092`.
