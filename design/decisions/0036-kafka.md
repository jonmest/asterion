# 0036 — Kafka Is an Effect on `librdkafka`

**Date:** 2026-12-22

## Context
Services tell each other what happened through Kafka. `std/postgres` (`0034-postgres.md`) showed the shape: an effect that code performs, a system effect that connects, and a library under it. Kafka is harder in one place, the groups that share out messages, where a mistake loses messages. So the library was chosen by what is proven there.

## Libraries that were compared
| Library | Groups | Why, or why not |
|---|---|---|
| `rdkafka` 0.40.0 on `librdkafka` 2.16.0, in C | The protocol of all servers, for more than ten years | **Chosen.** It is the client under those of Confluent for Python, Go, and .NET, and has TLS, PLAIN, and SCRAM. It costs a C build with OpenSSL |
| `krafka` 0.41.0, in Rust | Both protocols | We had a client on it that worked, also against Apache Kafka 4.1.1 and Redpanda 26.2.3. But it has one author, is ten months old, and says of itself that it is not proven in production at scale. It also asks for Rust 1.95, which would move the whole runtime library |
| `confluent-kafka` 1.1.0, by Confluent, a translation of the Java client | Only the new protocol of Kafka 4.0 | No SCRAM, no servers before 4.0, and three months old |
| `rskafka` 0.6.0, `kafka` 0.10.0 | None, or none that shares out partitions | |
| `kafka-protocol` 0.19.0 | Only the encoding of messages | Everything that is hard would be our own code |

## Choice
- **Two effects in `std/kafka`** (`[PRG-31]`): `Messages`, which code performs and `in_memory` handles in tests, and the system effect `Kafka`.
- **A crate `asterion-runtime-kafka`** on `rdkafka` `=0.40.0` (MIT) without its default features, with `libz-static`, `ssl-vendored`, and `zstd`. It may use `asterion-abi`, `asterion-runtime-io`, `asterion-runtime-objects`, `asterion-runtime-panics`, `asterion-runtime-values`, `rdkafka`, and `tokio`.
- **`librdkafka` (BSD-2-Clause) is built from the source in `rdkafka-sys` and linked statically**, with zlib, zstd, and its own LZ4 and Snappy. TLS and SCRAM come from OpenSSL 4.0.4 (Apache-2.0), built from the source in `openssl-src`. The rest of the runtime library stays on `rustls`. `Cargo.lock` names OpenSSL 4.0.4 and not the newest 4.1.0, which was two weeks old. OpenSSL 3.6 gets no more fixes, and the last 3.5 in `openssl-src` was from January.
- **The headers of musl come from the package of Debian**, version 1.2.5 as in Rust, by an address that is made from the content and with its SHA-256 (`compiler/runtime/with-musl.sh`). Rust brings musl without headers. `clang` compiles for both machines.
- **The start program with Kafka has a recipe of its own**, `just runtime-kafka`. `just runtime`, `just lint`, and `just test` need none of the C, so whoever does not touch Kafka notices nothing. A program that needs it when it is missing gets a message that names the recipe, the tests that need it say that they were skipped, and `just check-kafka` runs everything about Kafka.
- **`next` and `done` instead of a function in the runtime library.** `next` gives a message of a partition of which none is being handled, and `done` lets the next one of it come. So `consume` is a loop in tasks of a scope, written in Asterion, and the order within a partition needs no code of the program.
- **We tell the servers ourselves what is done**, every 200 milliseconds and until they take it. `librdkafka` can do that on its own (`enable.auto.commit`), but it stops while a group shares out its partitions again, which can take 10 seconds and more, and everything done meanwhile came again if the member stopped. The servers cannot hear of it either while they wait for every member to join again, so a member begins no new messages when they have not heard for 2 seconds. That costs a short pause of all members in a rebalance that takes long, instead of messages that are handled twice.
- **A group with `start: Newest` notes where it begins, and `auto.offset.reset` is always `earliest`.** The setting `latest` is what other programs use for this, but it holds whenever the servers know no place, also after a crash before the first message was done, and after a place was deleted, so it loses messages. So the member with partition 0 of a topic asks for the ends of all its partitions and notes them in one request (`member/starts.rs`). Each member noting only its own partitions would not do: after that, a partition without a place could be a new one, or one whose member crashed before the note. A place found by time would do, but the times of messages come from the clocks of those who send them.
- **A member says every second that it is there**, not every 3 seconds. The answer is also how it hears of a rebalance, so one ends sooner.
- **A thread for each member, and no waiting on the threads of the reactor.** `librdkafka` calls back when partitions come and go, and waits for the answer. That happens on the thread of the member, which answers when the message that is being handled has ended and the servers know it. Other calls that block run on the threads of Tokio for such work.
- **A queue for each partition**, from which the program takes messages itself. So `librdkafka` keeps the messages that wait and stops asking for more on its own. One shared queue would need partitions that are paused and started again, and each start would fetch their messages again.
- **The protocol of groups before Kafka 4.0**, which every server speaks, also the new ones. Its `cooperative-sticky` way stops only the partitions that move. All members of a group have to know it, which matters when a program in another language is in the same group.
- **A member gives up its topics before it ends.** `librdkafka` 2.16.0 and all before it since 1.6.0 forget to tell the servers when a member without partitions ends, and then the whole group stands still for 45 seconds. Its pull request 5613 (commit `26b39a8e`, 2026-12-18) mends that, and no version has it yet. We do not carry the patch: giving up the topics (`rd_kafka_unsubscribe`) leaves the group in the same way with a function that everyone uses, and the source stays the one of the package. The patch also covers an end in the middle of giving a partition up, which our order of steps never does: first the servers hear what is done, then the topics go, then the member ends. With a version that has the change, the step is not needed any more, and it does no harm.
- **No answer of our own to a message that fails.** Trying again, a topic for such messages, and leaving them out are each right for some programs. The failure ends `consume` unless the function handles it, so nothing is lost while nobody decided.
- **There are three start programs, and no more:** `asterion-start-plain` with what every program needs, `asterion-start`, the full one, with TLS, HTTP/2, the client of Postgres, compression, and whatever else is added that not every program needs, and `asterion-start-kafka`, the full one with the client of Kafka. At first there was one for each combination of clients. Each new client would have doubled them, and what a program saved was less than 1 MB. Kafka stays apart, because it alone needs C libraries that take minutes to build, and more than doubles the size.

## Costs
- The runtime library has 18 more packages from outside in its lock file: 155 instead of 137 (`compiler/ratchet.toml`). `krafka` would bring 35. Six of them are for the sources in C, and seven only run while `rdkafka-sys` is built (`num_enum` and what it needs).
- `asterion-start-kafka` was 13,537,648 bytes without the client of Postgres, 9,276,064 more than `asterion-start`, and 14,332,464 with it, as it is now. For arm64 they were 11,418,328 and 12,139,128. Most of it is OpenSSL. With `krafka` it was 7,390,960. No other start program changes.
- The first `just runtime-kafka` takes about four minutes with three jobs, needs the network and seven tools, and keeps about 1 GB in `compiler/runtime/target`.
- **Mistakes in OpenSSL, `librdkafka`, zlib, and zstd become ours to follow.** `just advisories` looks every night for known security problems in the packages of the runtime library, as it does for those of the compiler. OpenSSL 4.0 gets fixes until May 2027, so a newer version has to be in place before. The version 3.5 gets them until 2030, but the package that builds it was five versions behind.
- C code runs in the process of the program. A mistake in its memory is not a panic but the end of the program, or worse.
- A few texts of failures are those of `librdkafka` and name its settings.

## Reconsider if
- A library in Rust has proven itself with groups. All of `librdkafka` is behind seven operations, so it can take its place without a change of the language, and OpenSSL, the headers, and the recipe go away.
- `librdkafka` makes the new protocol of groups its default.
- The full start program gets much larger than a program should be. The runtime library should then be linked for each program.
- Programs need transactions of Kafka.
