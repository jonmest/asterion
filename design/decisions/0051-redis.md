# 0051 — Redis Is Written in Asterion

**Date:** 2026-12-22

**Status:** Replaced by decision 0090.

## Context
A service on several machines needs a place for what they all have to know now: who is signed in, what was looked up a moment ago, what is waiting to be done. That is Redis, or Valkey, which speaks the same protocol. `std/postgres` and `std/kafka` have a library in Rust under them, because what is hard there is done by others.

## Choice
- **The client is Asterion on `Net`** . The protocol (RESP 2) is five kinds of lines, about 80 lines of code, and everything else, such as sharing connections and connecting again, is what tasks, channels, and `defer` are for. It needs no new package, and a test can play the server with a handler of `Net`.
- **One effect, `Redis`,** which `redis.connect` handles with `Net`, as `std/dynamo` does with `Http`. `std/redis/memory` handles it without a server.
- **`Net.connect_tls`** (`[PRG-17]`) opens an encrypted connection. Every client that somebody writes in Asterion needs that. The settings of TLS moved from the clients of HTTP and Postgres to `asterion-runtime-io`, which may now use `rustls`, `rustls-native-certs`, and `tokio-rustls` with its feature `tls`. The start program without TLS does not have them.
- **RESP 2 and not 3**, because every server speaks it, and the types of the replies are known from the commands.
- **Commands are templates**, as in `cmd"set ${key} ${value}"`. Every `${}` is one part, so no value can become a command. The functions for everyday commands are written with it, and there is no second list of commands to learn for those that have no function.
- **A connection serves one request at a time**, and the next request takes the one that was used last. Many clients send the requests of all tasks over one connection. That is a little faster, but a command that waits, or a large reply, then holds up everybody, and a cancelled task leaves a reply that nobody reads.
- **The server in memory runs the commands themselves**, and not the functions of `std/redis`. So the test in `services/redis` can run one program with it and with real servers and compare what they print.
- **A lock gives a number**, larger for everybody who has it later. A lock with an end cannot be safe alone, and the number is what makes the writing safe that it protects.
- **`async.simulate_at`** (`[EFF-24]`) handles `Clock` together with `Async`, so that values end in a test when the code has slept long enough.

## Costs
- `asterion-start` is about 45 KB larger, for `Net.connect_tls`.
- No clusters: a server that answers `MOVED` gives a `Rejected` with that code. A server that stands in front of a cluster, and the managed services that have one address, work.
- No transactions that watch keys (`watch`). A script does the same in one step, and needs no second try.
- Every kind of command that we get wrong is our own mistake. The test compares with Redis 7 and Valkey 8.

## Libraries that were compared
| Library | Why not |
|---|---|
| `redis` for Rust | It is proven and has clusters. It would bring about 20 packages, and would still need a pool, limits for replies, and the functions around it. The limits for the size of a reply cannot be set from outside |
| `fred` | The same, and larger |

## Reconsider if
- Somebody needs a cluster. Then the client has to know which server has which key, which is more than a page of code.
- Another protocol needs the same pool of connections. It would move to a module of its own.
