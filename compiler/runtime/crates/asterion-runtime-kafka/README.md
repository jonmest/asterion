# `asterion-runtime-kafka`

The client of Kafka of the runtime library of the native target, on `rdkafka` and the C library
`librdkafka` under it (PRG-31, PRG-130 to PRG-134, decisions 0036, 0077, and 0088). What programs
call is written in Asterion over it, in `stdlib/src/net/kafka/`: whose fault a failure is, how long to wait
for the next try, and setting messages aside. Only the start program
`asterion-start-kafka` has it. It uses `asterion-abi`, `asterion-runtime-objects`,
`asterion-runtime-values`, `asterion-runtime-panics`, `asterion-runtime-tasks`, `asterion-runtime-io`,
`rdkafka`, and `tokio`.

## What is in it

- **`operations/`.** The operations of the effect `KafkaClient`: what comes from the program and goes
  back to it, and `finish`, which the start program calls when the system asks the program to stop.
  `operations/open.rs` has the clients, members, and readers that are open, by their numbers.
- **`settings.rs`.** What the program asks for as settings of `librdkafka`. TLS is off
  only with `plaintext://`. The root certificates are those of `SSL_CERT_FILE`, of `SSL_CERT_DIR`, or
  of the usual places of the system, or only those that the program gives.
- **`client/`.** `connection.rs` connects and sends messages: acknowledged by every replica, and kept
  once also when they are sent again. `reports.rs` is what `librdkafka` says to it: which messages are
  kept, and why connections end. `topics.rs` asks about topics, also for the members: whether they are
  there, where their partitions end, and whether their replicas are in step.
- **`member/`.** A member of a group. `membership.rs` is what the program has of it, and `shared.rs`
  what its thread does. The messages of each partition wait in a queue of `librdkafka` (`queue.rs`),
  and the program takes them from there without waiting. `lines.rs` says which partition gives the
  next message: at most one message of a partition is in work, which keeps their order, and one that is
  tried again waits at the head of its line. `batch.rs` collects many messages for one task. `moves.rs` is what happens when partitions come and go,
  and cuts off functions that take too long then. `notes.rs` is what the servers do not know yet: it is
  sent until they take it, and while it is late, no new message begins. `starts.rs` gives a group that
  wants the newest messages, or those since a time, its first places, before it reads. `counted.rs`
  follows from what `librdkafka` counts: servers that are away, what is left to read, transactions that
  hold up a partition, and what is wrong now. `stalls.rs` finds a damaged batch that `librdkafka` asks
  for again and again. `news.rs` says where a group begins and who shares its partitions. `watcher.rs`
  is what `librdkafka` calls.
- **`reader/`.** Someone who reads a topic without a group. `reading.rs` is its thread, `ends.rs` knows
  when everything came that was there at the beginning, and `steps.rs` keeps what the program did not
  take yet.
- **`notices/`.** What a person should hear of (`said.rs`): lines on the standard error, or entries for
  the log of the program if it takes them. `writing.rs` writes the lines, and `gone.rs` reads that
  messages were deleted. `servers.rs` reads the log of `librdkafka`
  for the servers that are away.
- **`problems/`.** The variants of `KafkaError` (`variants.rs`) for the errors of `librdkafka`
  (`codes.rs`), and the words that say what to do when a server cannot be reached (`reasons.rs`).
- **`blocking.rs`.** Calls that block, on threads that may.
- **`messages.rs`.** `Message`, `KafkaPlace`, `Received`, and `KafkaNotice` of `std/net/kafka` as Rust
  values and as objects.
- **`native.rs`.** Headers, lists of partitions, and names, read from the memory of `librdkafka`
  itself. `rdkafka` panics for a name that is not UTF-8, and anyone may send one.

## What callers rely on

- The order of the variants of `KafkaError`, `Login`, `KafkaStart`, and `Followed`, and of the fields of
  `KafkaMembership`, `KafkaMember`, `KafkaNotice`, `Message`, `KafkaHeader`, `KafkaPlace`, and `Received`, is
  that of `stdlib/src/net/kafka/`.
- A message is told as done only after `done`, and never before an earlier one of its partition.
- A message that `next`, `next_batch`, or `next_read` took and whose task was cancelled before it got it is given again.
- `leave` waits, also in a `defer` of a task that was cancelled, but not longer than 15 seconds, and
  `close` not longer than 4.
- A block can be cut off only if the task that called `next` runs it inside of an `async.timeout`, as
  `consume` does. That limit ends. Then `age` gives `None`, and the task has to call `again`.

## Heads-up when changing it

- **Most of `librdkafka` blocks.** Making a client, asking for topics, and dropping a client wait for
  the network or for other threads. They belong into `blocking::run` or on the thread of a member.
  Without waiting go sending, telling the servers what is done, and asking the queue of a partition
  with a limit of zero.
- **The thread of a member never stops asking for events.** A partition that goes to another member is
  remembered (`Going`) and let go in a later turn, because the servers must hear what is done of it
  before.
- **It calls back from its own threads.** The function that hears of new messages in a queue runs
  while the queue is locked, so it takes no lock of ours.
- **A message is taken from its queue without the lock of the member**, because it is copied then, and
  one of 20 MB would stop everything else. Meanwhile, its line counts as in work (`Next::Line`).
- **No limit is ended under the lock of the member** (`cut_off`). Ending one takes the table of all
  tasks, under which a message can come back to its line.
- **The last use of a consumer ends on the thread of its member**, because dropping it leaves the
  group. A task can keep it for a moment while it looks into a queue, which `live` waits for.
- **The texts of `librdkafka` are read** in `notices/servers.rs`, `member/watcher.rs`, and
  `problems/reasons.rs`, because it gives no numbers for them. A new version can change them. Then the
  tests with real servers fail, and a person reads its own words until that is mended.
- **Three small changes to `librdkafka`** are in `patches/`, and `with-musl.sh` makes them.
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
`compiler/crates/asterion-cli/tests/it/services/kafka/`, against a server that the test plays.

`just check-kafka-servers` starts Apache Kafka and Redpanda in containers (`with-servers.sh`) and runs
what needs a real server: transactions, messages by their time, and members that share partitions. These
tests do nothing unless `ASTERION_TEST_KAFKA` holds an address, such as `plaintext://127.0.0.1:9092`.
