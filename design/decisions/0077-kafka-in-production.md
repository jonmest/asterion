# 0077 - Kafka in Production

**Date:** 2026-12-23

This changes parts of `0036-kafka.md`: what a member does with a message whose partition goes, what it reads ahead, what it says, and when connecting gives up. The choice of `librdkafka` and the way places are noted stay.

## Context
The client was tried against Apache Kafka 4.1.1 and Redpanda 26.2.3. Nothing got lost, but a person who runs a program could not see why it stood still, and one slow message could stop a whole group. These were the numbers, on the same machine and with the same programs:

| | Before | Now |
|---|---|---|
| Reading 1,000,000 messages of 100 bytes, 8 partitions, 10 at once | 73,000 a second | 430,000 to 630,000 |
| Memory for 32 partitions with messages of 100 KB and a slow function | 551 MB | 77 MB |
| The same with messages of 10 bytes | 448 MB | 100 MB |
| 200 partitions with messages of 100 KB | 840 MB | 81 MB |
| The first message of a program | 500 to 1,000 ms | up to 21 ms, mostly 2 |
| A second member comes while a message needs 25 s | Both work on it for 9 s | It is cut off after 10 s, and only one works on it |
| SIGTERM while a message needs 3 s | It is cut off after 0.5 s | It ends, and is noted as done |

## Choice
- **10 seconds for a message when its partition goes, or when the program stops, and no setting.** While one member holds on to a partition, the others that gave one up wait behind it: with 40 s, a healthy member stood still for 37. Before, the partition went after 10 s and the function ran on, so two members worked on the same message. Now the function is cancelled. The price is that a function which needs longer is repeated at each deploy.
- **`consume` puts an `async.timeout` around each function, and the client ends it.** The runtime library cannot stop a function in the middle and go on with its task in another way: only the end of a scope does that. The limit itself is so long that it is never up. The alternative was a task for each message, whose number the client would have to learn. For the end of a limit from outside, `asterion-runtime-tasks` has two new functions, and `asterion-runtime-kafka` may use that crate.
- **The program finishes its messages when the system asks it to stop,** at the same time as web servers finish their requests, so a program with both needs 10 s and not 20. Up to 15 s for leaving the group and 4 s for messages that are still on the way follow, which is less than the 30 s that Kubernetes waits.
- **The runtime library writes notices to the standard error,** although no signature says so. (Decision 0110 changed this: they are entries of `Log`.) The alternative is an effect in each signature with Kafka, or silence, which is what we had. The same is said once a minute at most. The library will be able to take the notices into its log.
- **Connecting goes on until its limit is up.** After a night without power, programs start before Kafka does, and each would end again and again. A wrong password or a certificate that cannot be used still ends it at once, because no waiting helps. A server that hangs up at the first word can want TLS, but a proxy in front of one that is still starting does the same, so that is said after 2 s and tried again.
- **A lost connection is tried again after 1 s at most,** and not after up to 10. A message has 30 s, and one of those was lost while a server that had restarted was back for seconds already.
- **What is read ahead has a limit for all partitions together,** 64 MB. `librdkafka` has one for each partition only. A small one for each does not help either, because a server gives whole batches, and one batch can have a million small messages. This needs a change in its source.
- **A message that is tried again goes back to its partition,** and not into a list of its own. So the order holds, and the task that had it can work on another partition: with ten partitions that waited, ten tasks waited as well, and healthy topics stood still.
- **A task that was done with a message is not woken for the next one of the partition, and messages are copied without the lock of the member.** Both together made reading three times faster than the settings alone.
- **Batches of 16 KB,** as in the clients in Java, instead of 1 MB. A topic refuses a whole batch that is larger than its limit, so 1,000 messages of 1,000 bytes were too large for a topic that takes 50,000 bytes. With LZ4, 100,000 messages take as long as before.
- **Notices are written by a thread of their own.** Otherwise a program that collects logs and hangs would stop the messages as well.
- **The servers know a program by its name and that of its machine,** not by `asterion`. The function for that is in `asterion-runtime-io`, and the client of Postgres uses it too.
- **Two more changes to `librdkafka`,** each in a file with the name of what it changes, in `compiler/runtime/patches/librdkafka-2.16.0/`: the limit above, 30 lines, and the reason why a certificate was refused, which OpenSSL knows and `librdkafka` leaves out. For that, a connection over TLS also begins in the same function in which it goes on: before, the certificate could be refused in another one, without a word why, if the answer of the server was there at once. A version that these changes do not fit ends the build.

## What we did not choose
- **A shorter time until a member that crashed counts as gone.** 20 s instead of 45 would give its partitions to others sooner, but a machine that has no processor time for 20 s would lose them too, and its work would be done twice.
- **Partitions that are paused to keep the limit.** That is what the interface of `librdkafka` offers. But a pause throws away what waits, and what comes in the first answer is there before anybody can pause. It is only used for partitions that stand still while there is no room.
- **Asking the servers how large a batch a topic takes.** It needs a right that programs often do not have.
- **Failing when the password is refused later on.** Servers forget passwords for a moment when they are changed. So a line says it, and the client tries again.

## Found on the way
- A server that names an address which its clients cannot reach (`advertised.listeners`) is the most frequent mistake with Kafka. Connecting works then, and everything after it does not. The text for such a server says where the address comes from.
- After more than 45 s without any server, `librdkafka` joins its group under a new name, and the servers wait 45 s for the old one. That is a limit of the client in C and stays. A line says it.

## Costs
- A program with ten members in ten seconds writes some lines more than before, and tests that compare the standard error see them.
- A function that needs more than 10 s has to be safe to repeat, which it had to be before.
- Three changes to a library of others have to be looked at with each new version.
- When all partitions wait for a slow function, up to 64 MB stay in memory. It is one limit for all programs.

## Reconsider if
- `librdkafka` has a limit for all partitions, or says why it refuses a certificate. Then a change goes away.
- Programs need another time than 10 s for good reasons. Then the group needs the same one in all members, and a setting would have to say so.
