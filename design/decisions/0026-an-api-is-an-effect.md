# 0026 — An API is an Effect

**Date:** 2026-12-19

## Context
The notes page and the notes service share their types (`examples/notes_shared`, with `deriving (Codec)`), and everything else was written twice by hand. Before this record, the page had 91 lines in `src/api.ast` of `examples/notes_web`: URLs as text, methods, encoding, three kinds of problems, and decoding. The service had 217 lines in `src/routes.ast` of `examples/notes_api`: matching paths, decoding, status codes, and encoding. Nothing checked that the two agree on a path, a method, a name in a query, or which type comes back.

`later/remote-calls.md` already had a design with 14 rules, which `0006-smaller-core.md` put aside because most of it belongs in a library. This record says which part is a library, and which part the compiler writes.

## The design
The language has one big idea: a function says what it does, and the caller decides what that means. A service's API is such a thing. A package that both programs use declares it as an effect:

```ml
pub effect Notes {
  fn list(query: String) -> Array[NoteView]
  fn add(input: NoteInput) -> NoteView does Fail[NoteProblem]
  fn change(id: i32, input: NoteInput) -> NoteView does Fail[NoteProblem]
  fn remove(id: i32) -> NoteView does Fail[NoteProblem]
  fn stats() -> Stats
} deriving (Remote)
```

- **The page performs it**, as `Notes.list(query)`.
- **The service handles it** with its real code: `routes.serving` in `examples/notes_api` takes the notes from the store.
- **Between them stands a handler from the library.** On the side of the page, it turns each operation into an HTTP request and reads the answer. On the side of the service, `remote.answer` turns the request back into the operation and writes the result. Neither side writes a URL, a method, a status code, or a call of a codec.
- **A test runs the page's code against the service's real handler** in one process: through calls that are encoded and decoded, through the whole update loop of the page with `Http` answered by the service's function (`remote.with_service`), or with no calls at all, because without the handler of calls the same code simply runs against the service's handler of `Notes`.
- **Two kinds of failure stay apart.** A failure of the service's code is in the type of the operation (`does Fail[NoteProblem]`, `[EFF-44]`), and reaches the caller as the failure of that one call. A problem on the way is a `CallProblem`, one fixed type of the library for every API: `Unreachable`, `OtherVersion`, `Denied`, `Refused`, `Unreadable`.

### What the library does, and what the compiler writes
A library cannot write a handler for an effect that it does not know. An effect is not a type parameter, and there is no reflection, so `handle body() { ... }` needs the name of every operation. Row variables go a long way, though: `remote.exchange` takes "the handler of the API" as an ordinary value, with a row variable for the effect that it removes, so it works for every API without naming one.

So the part that knows the operations is written next to the effect, by `deriving (Remote)`: a sum type `NotesCall` with one variant for each operation, a handler function `Notes.through` with one clause for each operation, and a function `Notes.serve` with one branch for each call. `[PRG-20]` defines them as the same as declarations that a person writes, and a package may still write them by hand. The compiler writes them as that text, about four lines for each operation, and parses it, so every later step treats them as any other code, and `[EFF-39]` and the check of `match` check them as well. Each part of the text that stands for a part of the effect keeps the place of that part, so that a type without `Decode` is reported at the operation that sends it, and everything else is found at the word `Remote`. The editor shows them when a name refers to them, but not in the outline of the file, and the package surface (`[PKG-14]`) writes the type of the calls as a fixed text, so that a change of the effect is one change.

The functions are named after the effect, as `Notes.through`, which `[EXP-40]` already reads as "the function of the module of the effect", so that two effects of one module can both have them, and nobody has to import them by name. The type of the calls has an ordinary name, `NotesCall`, because a type under the name of an effect would need a new kind of path in types and patterns for this one use. The code that is written names every variant with its type, as `NotesCall.Stats`, so a variant may have the name of another type of the module. In it, `remote` is always `std/remote`, except in the types that it copies from the effect, so a module needs no import of `std/remote` for it, and may use the name `remote` for something else.

What cannot be written is an error at the operation: type parameters, a `local` parameter or a function, failures of more than one type, the names `through` and `serve`, two operations with the same variant, and a type without `Encode` or `Decode`. Other effects than `Fail` are already an error of `[EFF-44]`.

`Api`, the path and the version, stays a function that a person writes, one line next to the effect. `deriving (Remote)` takes no arguments: the grammar of `deriving` has room only for the name of a function, and a version in a list of derived traits is easy to overlook when the effect changes.

The library `std/remote` does everything else: requests, answers, the version, problems, the effect `Caller`, the commands of a page, and the service in the same process for tests (`[PRG-20]` to `[PRG-23]`).

### The page under `update`
The page of `examples/ui` cannot wait in `update`, which is pure and gives back a `Cmd` with a request and a function from the response to a message. Two shapes were tried.

**The call in a task.** A command would carry code that performs `Notes`, and `ui` would run it in a task under `through`:
```ml
fn load(query: String) -> Cmd[Msg] { ui.task(fn() Listed(query, Notes.list(query))) }
```
It reads well, but `Cmd` would need a new variant and a row for its effects, and a test could not compare the command: it holds a function, and the only way to see what it asks is to run it under a handler that records.

**The call as a value (chosen).** `remote.exchange` runs the code of one call under `through` until the call, which it stops. The call becomes the request. The function for the response runs the same code again with the answer as the result of the call, so the message gets a value of the operation's own type:
```ml
fn load(model: Model) -> Cmd[Msg] {
  let query = model.query
  api.call(fn() Notes.list(query), fn(result) Listed(query, api.only(result)))
}
```
`api.call` is three lines of the page around `remote.exchange` and `ui.send`. `ui` is unchanged, and a test compares the call: `call_of(cmd) == List { query: "" }`. Running the code twice is safe because it is a function that only makes the call. A body that makes no call is a panic, and a second call gets `Unreadable`.

Code that is not a page, such as a program that calls a service or a test, uses `through` directly: `Notes.through(fn(call) remote.send(api, address, call), work)`. A problem on the way then ends the code under `through`, as a failed connection would.

## The wire
- **One request for each call:** `POST <path>/<operation>`, such as `POST /api/notes/list`, with the arguments as a JSON object by the names of the parameters: `{"query":"tea"}`. The operation's name is the variant's name in lower case with `_` between words. The result is the JSON of the value. So it works with `curl`, and each operation has its own line in the log of the service.
- **Status codes:** 200 with the result, 422 with the operation's own failure, and 400, 403, 404, 405, and 409 with `{"problem": "..."}` for calls that the service refused before its code ran.
- **Only `POST` for now.** A `GET` for operations that only read would let the browser and proxies cache them, and would give links. But the effect would have to say which operations only read, which needs a way to mark an operation that the language does not have, and the arguments would need a second encoding in the query. It can come later without changing the calls that are there: a call with `POST` stays valid.
- **The arguments are one object, not the encoded variant.** `{"type":"List","query":"tea"}` in the body would have needed no work, but the name of the operation then is in two places, and the path is what logs, proxies, and people look at.

## Compatibility
A page that was built against an older `Notes` talks to a newer service when a tab stays open over a deployment, which is the usual case on the web.

| Change | What happens without a version |
|---|---|
| An operation is added | Nothing: the old page never calls it |
| An operation is removed | The old page gets 404 for it: `Refused` |
| An `Option` field is added to an argument or a result | Nothing: a missing `Option` is `None`, and unknown fields are ignored (`[TYP-39]`) |
| A required field is added to an argument | The service refuses the call with 400: `Refused` |
| A variant is added to a result | The old page cannot read the answer: `Unreadable` |
| A field or a variant is renamed | One of the last two |

A page that gets one of the last rows shows a message about data, which is wrong: the data is fine, and the page is old. So every request carries the header `api-version` with the version of its `Api`, and the service answers a different one with 409, which the page reads as `OtherVersion` and shows as "Load the page again". A request without the header, as from `curl`, is not checked.

The version is text in the shared package, which people change with every change that an older caller cannot use. It is not a hash of the effect and its types that the compiler makes. Such a hash changes with every change, also with the first rows of the table, which an old page can use: each deployment would then tell every open page to load again, and people would learn to ignore it. And it cannot see a change in meaning that keeps the types, as a field that now counts in cents. The check of compatibility (`RMT-13`), which knows the table, is the way to help people with the version.

## Who may call
The effect of an API says nothing about HTTP. The service learns about the request through a second effect, `Caller`, which `remote.answer` handles around each call: `Caller.header(name)` gives a header, and `Caller.deny(reason)` stops the call with 403, which the caller sees as `Denied`. The service installs its handler of the API inside the function that it gives `remote.answer`, once for each call, so that the clauses of the handler reach the `Caller` of that request:
```ml
remote.answer(api(), request, fn(call) serving { Notes.serve(call) })
```
Today `routes.ast` of `examples/notes_api` checks nobody. A test of `[PRG-22]` shows a handler that lets only a caller with the right header add a note.

## What was considered and not chosen
- **Only data types for calls, with one function for each side written by hand in each program.** It is what `std/remote` asks for, but in one place: the shared package. Written in each program, it is the duplication that was there before.
- **A schema language,** such as OpenAPI, Protocol Buffers, or GraphQL. It is a second language for types that Asterion already has, and needs a tool that writes code from it in a build step.
- **Generated clients** from such a schema or from the service. Generated code is read by nobody and goes out of date, and a build step is one more thing to run. Here the only thing that is written for each operation is checked by the compiler like all other code.
- **A handler written generically in the library.** Not possible without effects as type parameters or reflection, which would be a large change to the language for this one use.
- **Functions that `std/remote` is generic over,** as `remote.through[Notes](send) { ... }`. It needs an effect as a type argument, which the language does not have.
- **The written declarations as plain functions of the module,** as `through` and `serve`. Two effects of one module would clash, and so would a function of the person with the same name.

The difference from tRPC, server functions, gRPC, and generators of OpenAPI: one declaration that the compiler already checks, no generated files, no schema, no build step, and the transport is a handler that can be swapped. HTTP with JSON is the first one. A binary encoding, one connection for many calls, or a test double later do not touch the page or the service.

## What it costs
- The operation's name is a variant, so code that is not written by `deriving (Remote)` may have to name the type of the variant, as a test does with `NotesCall.Stats` next to the record `Stats`.
- An effect in the shared package with the same name as a type of the page clashes. In the copy of the page, the type `Notes` of the model became `NoteList`.
- A result of an operation that can fail is a `Result` inside the `Result` of the call, in a page message. The page has a function `either` that makes one `Result` with both kinds of problems.
- The code of `exchange` runs twice. It is cheap, but code that only reads a value in the second run sees the answer; there is nothing else for it to do.
- The type of the calls derives `Eq` and `Debug`, so that a test can compare calls, and every type of a parameter needs them as well.
- A type without `deriving` that a call sends gets one message for each trait that it lacks, at the same place, up to four.

## In numbers
In the copy of the example, which has since replaced the original under the names `examples/notes_shared`, `notes_web`, and `notes_api` (the "Before" column is the original, in the history of the repository):

| | Before | By hand | With `deriving (Remote)` |
|---|---|---|---|
| The page's calls (`api.ast`) | 91 | 55 | 54 |
| The service's routes (`routes.ast`) | 217 | 93 | 93 |
| The shared package (`notes_shared`) | 34 | 104 | 63 |

The shared package by hand was `lib.ast` with 57 lines and `calls.ast` with 47. With `deriving (Remote)`, `calls.ast` is gone, and `lib.ast` has three more lines for `api` and its comment, and one more line of its first comment. The old `routes.ast` also has `/import`, about 55 lines, which stays a plain route beside `remote.answer` in `importer.ast` (about 70 lines with its error answer), because it is a call to another server and not part of the page, and the other server need not be written in Asterion. It is not in the numbers above. Apart from it, nothing in the new files is about URLs, methods, status codes, or JSON except the lines of `route` that hand a request to `remote.answer`.

## Values over time
Added later, as `[PRG-24]` and `[EFF-48]`: the notes page shows a note that another page adds, changes, or deletes, without loading again. No status or path of a call that gives one value changed.

- **The type.** An operation gives `Stream[T]` of `std/remote`, as `fn changes() -> Stream[Change]`. The handler of the service answers it with `remote.stream(channel)`, a channel that it subscribed to in its clause, so a change that happens after the clause is in the stream, and one before it is in the list that the page loads after `Opened`. The caller reads it with `remote.next`, which gives `Some(value)`, `None` at the end, and fails with a `CallProblem` when the connection breaks; `remote.close` ends its use. A channel is the only way to make one on the service, because a channel already has an end (`close`), back pressure, and a place in a scope, and a function that pulls would need all three again.
- **The wire.** The answer is 200 with `content-type: text/event-stream`, and each value is `data: <JSON>` and an empty line, as browsers and proxies know it. After 15 seconds without a value the service sends the comment `:`, because proxies close a connection that is quiet for 30 to 60 seconds, and because only a write finds out that a page is gone without saying so. A call that is not answered with a stream is read as any other answer, so a refusal, a version that does not match, or an unknown path gives the same `CallProblem` as before.
- **`remote.answer_in_parts`.** `remote.answer` keeps its row, and answers an operation that gives a stream with 501 and a text that names `answer_in_parts`. Adding `HttpParts` to the row of `answer` would have changed every service and every test that calls it, and only a service with streams needs it, as `http.serve_in_parts` beside `http.serve`.
- **No `Fail` on such an operation.** `deriving (Remote)` reports it. A problem before the first value is a refusal, which reaches the caller as a `CallProblem`; one after it ends the stream. A failure in the type of each value would mean a `Result` for every value that no caller can handle in a better way.
- **What cannot be derived.** A `Stream` as a parameter (the page cannot send one), and a `Stream` inside another type (it is the whole answer, never a part of one), each with a message at the operation.
- **Publishers.** `std/async` has `publisher`, `subscribe`, `publish`, and `subscribers` (`[EFF-48]`), and `try_send` (`[EFF-23]`). `publish` never waits: a subscriber whose channel is full is closed and dropped, so a slow page loses its stream and loads the list again, and cannot hold up the service. The channels of subscribers belong to the scope of the publisher but put nothing into it, so a page that leaves keeps nothing there; when the request of a page ends, its task is cancelled, the stream is closed, and the subscription with it.
- **The page.** `update` stays pure: `remote.listen` gives the request and a function that makes a message of what the page hears, `Opened`, `Next(value)`, `Ended`, or `Lost(problem)`, and `ui.run_page_subscribed` keeps open the streams that `subscriptions(model)` asks for. Two subscriptions are the same stream when their requests are equal, because the arguments of the call are in the request, and a key written by hand could be forgotten. A stream that ended counts as open until the model stops asking for it, so `update` decides when to listen again, with `ui.after`; the notes page waits two seconds. `Opened` is a message of its own so that the page loads the list after the subscription exists and misses no change.
- **A search.** Without a search, the page puts a changed note into its list and takes a deleted one out. During a search, a new or changed note loads the list for the search again, because only the service knows what matches, and a stream for each search would open a connection for each key that is typed.
- **Tests.** `remote.with_api(api, serve, body)` answers `Http` in one process, streams included, so a test of a package runs a page that listens against the code of the service without a network; `examples/notes_api` has one where one page adds and deletes and another sees both.

In numbers, with the service on one core (Node 26): 1,000 open streams of the notes service took 85 kB each, used no processor while quiet, and one change reached all of them 170 ms after the request that made it. The page and the service each grew by about 30 kB, and a program that uses no stream is byte for byte as before, because `try_send` and publishers are their own part of the runtime (`[PKG-23]`), and the runner of the pages has a loop of its own for streams.

What it costs:
- The caller reads a stream one byte at a time, because a `Stream` value cannot keep the bytes that came after an event. For changes of a list, which are small and rare, it does not matter.
- A browser opens at most six connections to one address over HTTP/1.1, and an open stream keeps one. A page should have one stream, and many tabs of one page share the limit. HTTP/2 does not have it.
- `Stream` has the same name as the `Stream` of `std/http`, which reads a body in parts. A file that needs both imports one by its module.
- Two streams are equal only when they are the same stream over HTTP, so `==` of a value with itself can be `false`, as for `NaN`. `Answer` derives `Eq`, and tests compare answers.

## What is left for later
- **Time limits, request IDs, retries, logs of all calls, and `Secret[T]`** (`RMT-04`, `RMT-05`, `RMT-09` to `RMT-11`). A `send` can add a time limit with `async.timeout`, and the service can log in its route; nothing more is decided.
- **A check of compatibility across versions** (`RMT-13`): the comparison of `[PKG-14]` could say which changes of an effect break older callers, and change the version only for those.
- **`GET` for operations that only read** (see "The wire").

## Reconsider if
- An API needs other names for its calls than those of its operations: it then writes the declarations of `[PRG-20]` by hand, and if that becomes common, `deriving (Remote)` needs a way to name them.
- A program that is not a page needs to call another service in many places: `through` around all of its code may then be too coarse, and a failure on the way should be at the place of each call, as `RMT-02` wanted.
