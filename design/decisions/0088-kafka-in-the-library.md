# 0088 - Kafka in the Library

**Date:** 2026-12-23

`std/net/kafka` takes the place of `std/kafka`. This changes parts of `0036-kafka.md`: that nothing is tried again on its own, what a member is, and how tests work. `0077-kafka-in-production.md` has what lies under it in the runtime library.

## Context
With the first module, each program that reads messages and writes to a database had to write the same 60 lines: try again while the database is away, but not for ever, send what is wrong to another topic, and stop if everything is wrong. Those that did not write them stopped at the first message with a mistake. Those that wrote `match` with a `forward` in it emptied their topic when the database was away: 20,000 messages were in the other topic within 3 seconds.

## Choice
- **`consume` tries again on its own, and whose fault it is decides.** `is_temporary` of the failure answers that (record 0082): a database that is away is not the message's fault, and a message that is no JSON is. `can_retry` would be the wrong question: after a lost connection nobody knows whether the row was kept, and here every block is safe to repeat anyway.
- **For a time (15 minutes), and not for a number of tries.** Five tries are over in seconds. An outage that is longer than `retry_for` sets one message of each partition aside in that time, and at most ten.
- **Ten in a row end `consume`.** If nothing goes well, the messages are not what is wrong. It is no setting: whoever wants a hundred wants to empty the topic.
- **Without `set_aside`, a wrong message ends `consume`.** Nobody decided to go on without it, so the program does not either. The notice names the message and the parameter.
- **A message that is set aside has the reasons in its headers,** and everything it had. It has the time of the message, because the new one gets a time of its own.
- **`send` gives nothing.** It gave the `Place` before. A value that nobody uses is an error, so each caller wrote `let _ =`, and no program did anything with the place.
- **`decode` fails with a `DecodeError`,** and not with a variant of `KafkaError`. What is in a message is not Kafka's business, and `consume` takes three kinds of failures.
- **CloudEvents are given as the text of one JSON object, in whichever form they came.** So a type with `deriving (Decode)` reads both, and a source of events needs to know nothing of Kafka.
- **`read` and `follow` are streams, and `consume` is a function with a block,** because the end of the block means something there: the message is done.
- **`logged` and `measured` are blocks around the work,** as for HTTP and databases. Without `logged`, the notices stay on the standard error. (Decision 0110 changed this: `connect` writes them into the log, and there is no `logged`.)
- **`collected` has three partitions for each topic,** the same one for a key as a real server. With one, every program looked as if its messages were in order. The members of a group share the partitions, tries take their time, and nothing ends before the last reader has nothing to do. With `twice`, a test shows whether a block is safe to repeat.
- **What a member does while it waits, collects a batch, or loses a partition is in the runtime library.** Everything else is written in Asterion over it: whose fault it is, the pauses, setting aside, ten in a row, halving. Both `connect` and `collected` run the same code for that.

## What we did not choose
- **Batches that are held while they wait for their next try.** They go back to their partitions, so a partition that is asked for goes at once, and the next batch has what came meanwhile.
- **Trying each message of a batch alone** when one is wrong. Halving needs 28 tries for one in 10,000.
- **A function for the notices** (`on_notice`). It would be a second way beside the log.
- **`Kafka` as an effect that programs handle.** Its operations are what the library needs, and they change with it. Tests use `collected`.
- **Pausing `read` when a server is away.** It waits without an end, and says so. `async.timeout` limits it where somebody waits for the answer.

## Costs
- `consume` has eight parameters. Four programs of ten need two of them.
- `KafkaMember`, `KafkaMembership`, `KafkaReader`, `KafkaNotice`, and `KafkaConnection` can be seen from outside, because the operations of an effect name them. Nobody needs them.
- A block that does nothing takes 10.5 µs of processor time for each message, and took 7.9 µs with the first module: about 290,000 messages a second and not 325,000 with `at_once` 10. Each kind of failure that goes through `async.timeout` costs half a microsecond. A block that asks a database takes a hundred times as long, and `consume_batches` handles 385,000 a second with a fifth of the processor time.
- A reason that is set aside is the text of a failure, and this can have a part of the message in it.

## Reconsider if
- Many programs need more than three kinds of failures in a block.
- An effect can have operations that only its module sees. Then five names go.
