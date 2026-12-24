# 0089 — Messages and Calls in the New Library

**Date:** 2026-12-23

**Status:** Accepted.

## Context
`0054-protocol-buffers-and-grpc.md` says why Protocol Buffers and gRPC look as they do: only `.proto` files say what messages are, the modules are kept in the repository, and a service is an effect. That stays. When the library was written anew, these modules had 45 and 123 public names, of which a person needs about 10 and 25, a stream of their own beside that of the library, no way to read what a newer service sends as JSON, and a server that ended calls in the middle at each deploy.

## Choice
### Protocol Buffers
- **`std/encoding/proto` is what people call, and `std/encoding/proto/coding` what made code calls.** The trait is called `ProtoMessage`, because a type of the program is often called `Message`.
- **Writing JSON can fail.** The standard has no JSON for a time after the year 9999, and for others. Until now such a message was written as JSON that no other library reads. A failure names the field. Leaving the value out, or a panic, would hide where it came from: such values come from others.
- **An `Any` whose type is not known has no JSON**, as in the libraries of others. It was written with its bytes in base64, which nobody else reads. `types: [orders_file]` names files whose messages can be in it.
- **`ignore_unknown` is off unless it is asked for,** as in the standard: a name that is written wrong should be found. Services that answer others need it, and say so.
- **A field whose value has the form of another type is unknown,** as in the libraries for Go, C++, and Python. It was a failure of the whole message. This happens when the type of a field was changed, and a program that does not need the field can go on. Which forms a field has comes from the description of the file, so the code that is written says nothing about it.
- **A new row of masks for records with more than 64 fields** (`asterion-abi`). An object has one word whose bits say which fields hold objects. Those with more fields have further words after the last field. The other way was a layout of its own for large objects, whose every use would have needed a second path. Small objects are as before.

### gRPC
- **`MessageStream[T]` is the `Stream` of the library.** `for order in Orders.watch(request)? { .. }` reads it, and `map`, `take`, and the others work.
- **An operation that gives a stream does not fail itself.** With a failure of the operation and one of the stream, each use had two `?`. So the first message, or the end, tells what went wrong, as everywhere in the library. `grpc.failed(status)` is such a stream.
- **`grpc.messages(scope, stream)`** is for a stream that needs more effects than a call has, such as `Database`. The type of an operation cannot have the effects of whoever handles it, because the caller sees the same type. A task of the scope has them.
- **The settings are parameters**, of `Target.new` and of `serve`. A `Target` shows only its URL in a log, because headers hold tokens.
- **A panic ends its call, and the system can ask a server to stop,** in the same way as for web servers (`0068-a-panic-in-a-request.md`). This was missing because the border of a request was a part of `std/http`. It is one function of the runtime library now, which both use.
- **A client asks every five minutes whether a server is there,** and not each minute. The libraries for Go, Java, and C++ count more than two questions within five minutes, while they send nothing, as an attack, and end the connection with all of its calls. So a stream on which nothing happened for some minutes would have broken.
- **The system of a client notices a machine that was switched off within 20 seconds,** because nothing that is sent to it is received (`TCP_USER_TIMEOUT`, as the libraries for Go and C++ do). Without that, TCP notices it after about a quarter of an hour, and all calls would have run out of time until then. The other way was to begin a new connection after each call that ran out of time: a server that is only slow would have got more connections the slower it is. Setting this needs `socket2`, which the client of Postgres has already.
- **`async.timeout` around a call gives `None`, and never the `DeadlineExceeded` of the server.** Both have the same time, so it was chance which one came first. The server hears a tenth more, at least a tenth of a second. It stops at once when the caller goes away in any case.
- **What comes on a call is taken from the connection at once, into one buffer.** `h2` ends a connection on which too many small frames wait, because each needs some 100 bytes besides its content. So a stream of a few thousand small messages whose reader was slow for a moment broke, with all other calls of the connection. A task for each call takes the frames now, and the other side gets room for more only when the program takes a message, so the buffer has the size that `[PRG-75]` says. Only a higher limit would have been less code, and would have let every client fill twenty times that size.
- **A server refuses a call that is too many with `REFUSED_STREAM`** and not with a status. HTTP/2 says that nothing of such a call was done, so every client can make it again.

### APIs that are effects
- **`std/net/remote` has 9 names, and `std/net/remote/calling` the others.** It had 48 in one module. Most programs need `Api`, `Feed`, `CallProblem`, `Caller`, and what `deriving (Remote)` writes. The rest is for the written code, for pages that keep their requests as values, and for tests.
- **`Notes.route(serving)` in place of `Notes.receive(request, serving)`.** A server is a list of routes, and `receive` had other effects as soon as an operation gave a feed. `calling.answer` is there for code that has one request.
- **`Notes.answered(serving)` is new,** so that the test of a page needs one line for its service.
- **`Caller.request()` in place of `Caller.header(name)`,** which gives everything that `Request` has, such as `cookie`, once.
- **`Invalid(mistakes)` has every value that a check refused,** in place of `Invalid { at, reason }` with the first one: a form with two wrong fields shows both reasons at once, and `draft.send` of `std/web/page` puts each beside its field. If the call is of the wrong form as well, the caller is broken, and it gets `Refused` with the whole text.
- **`Caller.sign_in()` and `SignedOut` with the status 401.** A page wants to show a form for signing in, and could not tell that from a call that this person may not make: both were `Denied` with a text.
- **An answer has at most 16 MiB.** A request had a limit and an answer had none. A longer one is `Unreadable` and not `Unreachable`, because another try does not make it shorter. `most_bytes` and `origins` are parameters, in place of six functions.
- **Calls of several tasks go at the same time.** `Notes.at` gives a function to `Notes.through`, so its clause has a turn (`[EFF-33]`), and the native target kept that turn while the function waited: five calls of 0.3 s took 1.5 s. The turn was wrong and not this module, so it was changed there, for every handler (`0029-the-native-spine.md`).
- **Every caller has the version of the service on its answers, and says its own.** This stays as it was: one that is older gets 409 and `OtherVersion`, and a `curl` without a version is served.

### What left the library
`ErrorInfo`, `BadRequest`, and the others of `google/rpc/error_details.proto`, and reflection, are the package `grpc_extras` in `packages/`. They are almost only made code, a package can do them as well, and few services need them. It is built as a stranger would build it, so it says what is missing:
- `asterion proto` can make modules whose declarations are for the package only (`internal = true`), because an index cannot pass on what is public already.
- `coding.File` has `declares`, `path`, `description`, and `imports`, and `std/net/grpc/stubs` has `service_name` and `service_file`.

A `.proto` file that imports `google/rpc/status.proto` or `error_details.proto` needs a copy of these files, as with `protoc`. The compiler brings only those of `google/protobuf`.

## Costs
- Whoever writes JSON of a message has a `?` more.
- `asterion proto` has to be run again for each package with `.proto` files. Handlers of operations with streams change: `resume(stream)` in place of `resume(Ok(stream))`.
- In a clause, a stream that needs effects has `grpc.messages(scope, ..)` around it, which was `grpc.stream(scope, fn(out) ..)`.
- A `match` over a `CallProblem` needs a case for `SignedOut`, and one for `Invalid` goes through a list.

## Speed
An order with five items, in native programs, against the modules before:

| | Before | Now |
|---|---|---|
| Writing it 100,000 times | 3.8 s | 3.3 s |
| Reading it 100,000 times | 4.4 s | 3.9 s |
| Writing its JSON 10,000 times | 1.8 s | 1.4 s |
| Reading its JSON 10,000 times | 2.2 s | 1.7 s |
| Writing and reading one with many items | 1.0 s for 2,000 | 0.4 s for 50,000 |

A message with many parts copied all bytes before each part. Reading makes few objects besides those of the message: no pair for a number and the place after it, and no list for a field that is there once.

## Reconsider if
- The first drawing of a page takes a handler such as `Notes.answered(serving)` for its service. Then `calling.answer_in_parts` is only for servers with one function for all requests.
- `async.retry` around a call should wait as long as a `RetryInfo` says for more than one service: then `retry_after` could be read from the header `grpc-retry-pushback-ms` as well.
- Many programs write a message only to change one field. An index of the fields in the bytes would then be faster than reading all of them.
