# 0054 — Protocol Buffers and gRPC

**Date:** 2026-12-22

## Context
Programs in all languages talk to each other with gRPC, and many also write files and messages with Protocol Buffers. A service of ours has to call theirs and be called by them. `std/remote` (`0026-an-api-is-an-effect.md`) is for two programs in Asterion, and stays the way for a page and its service.

## Choice
- **Only `.proto` files say what messages are.** The other way would be numbers at the fields of a type of the program, with a trait to derive. Services of others come as `.proto` files, so those had to work in any case, and a second way beside them would need new syntax and a rule for each type. A service that is ours needs the file as well, because its callers in other languages do.
- **The modules are kept in the repository.** `asterion proto` makes them, and a build only says when they are old. An editor, a review, and somebody who reads the code on the web see plain code, and nothing runs during a build. Making them in each build would hide them and slow every build down.
- **A record has the field `unknown`.** Fields that a program does not know come back out, as the rules of Protocol Buffers want. The cost is a field that everybody sees. `Order.empty()` with `with` hides it, and keeps code working when a message grows.
- **Our own reader of `.proto` files**, the crate `asterion-proto`, which uses no other package. The crate `protox` 0.10.0 does this well, but brings about 22 packages, two versions of `syn` among them. The language is small. What we read was compared with `protoc` 35.1: the descriptions of files with every kind of field were the same.
- **Encoding is written in Asterion**, in `std/proto`, so it works in a page as well. 1600 random messages went to the library of Google for Python and back, as bytes and as JSON, without a difference.
- **JSON and reflection read the description of the file**, which each module has as text. So a message needs two functions and not four, and tools get what they expect.
- **A service is an effect**, as an API of `std/remote` is. Here every operation can fail with the same type `Status`, because gRPC has one, and a call that gets no answer fails in the same way.
- **The time of a call is `async.timeout`.** The runtime library looks at the time limits around the task that calls, and tells the server the shortest. The server puts the code of the call under a limit of its own. So a time limit goes through any number of services, and there is no second kind of time limit to learn.
- **The system effect `Grpc` begins calls and takes them. What happens on an open call needs only `Async`**, as with a channel. So a function that reads a stream does not name the network, and a test gives it a stream of its own.
- **A crate `asterion-runtime-grpc` on `h2` 0.4.21**, with `http` 1.6.0 and `bytes` 1.12.2. All three were there already under hyper. It may use `asterion-runtime-http`, which gives it addresses and TLS, `asterion-runtime-io`, `asterion-runtime-objects`, `asterion-runtime-panics`, `asterion-runtime-tasks`, `asterion-runtime-values`, and `tokio`. gRPC needs trailers, a body in both directions at once, and to hear at once when the other side leaves. `h2` has these directly, and hyper hides the last one. `tonic` would bring its own idea of services, `tower`, and more packages for what is about 1000 lines here.
- **The full start program has it**, so there are still three (`0036-kafka.md`).

## Costs
- `asterion-start` is 10,289,600 bytes instead of 9,884,096. `asterion-start-plain` stays at 3,553,008. `asterion-start-kafka` is 19,598,224 bytes. No package is new.
- A `.proto` file that changes needs `asterion proto` again. A build reminds of it.
- The first line of a program with messages is `import std/proto`, also when it only writes `Order.empty()`.
- `Bool` implements `Ord` now, because `map<bool, ...>` needs it, and `f64` and `f32` have `to_bits` and `from_bits`.

## Tested against others
The client and the server for interoperability of gRPC for Go, version 1.86, ran against ours: 14 cases with our server and 13 with our client, with all kinds of calls, cancelling, time limits, metadata, and failures. `grpcurl` used reflection and health, and gRPC for Python 1.86 used gzip, 400 messages with a slow reader, and 20 threads.

## What we left out
- **gRPC-Web.** A page would need a server that translates, and it has `std/remote`.
- **Several addresses for one name, and trying again on its own.** A proxy or `resilience.retry` with `is_transient` does that.
- **Extensions of `proto2`** are unknown fields.

## Reconsider if
- A program spends much of its time on messages. `split` and `join` of `std/proto/wire` could then be functions of the runtime library.
- Pages have to call services of others that speak gRPC-Web.
