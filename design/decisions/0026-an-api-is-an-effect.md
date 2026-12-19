# 0026 — An API is an Effect

**Date:** 2026-12-19

## Context
The notes page and the notes service share their types (`examples/notes_shared`, with `deriving (Codec)`), and everything else was written twice by hand. The page had 91 lines in `examples/notes_web/src/api.ast`: URLs as text, methods, encoding, three kinds of problems, and decoding. The service had 217 lines in `examples/notes_api/src/routes.ast`: matching paths, decoding, status codes, and encoding. Nothing checked that the two agree on a path, a method, a name in a query, or which type comes back.

`later/remote-calls.md` already had a design with 14 rules, which `0006-smaller-core.md` put aside because most of it belongs in a library. This record says which part is a library now, and which part waits for the compiler.

## The design
The language has one big idea: a function says what it does, and the caller decides what that means. A service's API is such a thing. A package that both programs use declares it as an effect:

```ml
pub effect Notes {
  fn list(query: String) -> Array[NoteView]
  fn add(input: NoteInput) -> NoteView does Fail[NoteProblem]
  fn change(id: i32, input: NoteInput) -> NoteView does Fail[NoteProblem]
  fn remove(id: i32) -> NoteView does Fail[NoteProblem]
  fn stats() -> Stats
}
```

- **The page performs it**, as `Notes.list(query)`.
- **The service handles it** with its real code: `routes.serving` in `examples/notes_remote_api` takes the notes from the store.
- **Between them stands a handler from the library.** On the side of the page, it turns each operation into an HTTP request and reads the answer. On the side of the service, `remote.answer` turns the request back into the operation and writes the result. Neither side writes a URL, a method, a status code, or a call of a codec.
- **A test runs the page's code against the service's real handler** in one process: through calls that are encoded and decoded, through the whole update loop of the page with `Http` answered by the service's function (`remote.with_service`), or with no calls at all, because without the handler of calls the same code simply runs against the service's handler of `Notes`.
- **Two kinds of failure stay apart.** A failure of the service's code is in the type of the operation (`does Fail[NoteProblem]`, `[EFF-44]`), and reaches the caller as the failure of that one call. A problem on the way is a `CallProblem`, one fixed type of the library for every API: `Unreachable`, `OtherVersion`, `Denied`, `Refused`, `Unreadable`.

### What a library can do, and what it cannot
A library cannot write a handler for an effect that it does not know. An effect is not a type parameter, and there is no reflection, so `handle body() { ... }` needs the name of every operation. Row variables go a long way, though: `remote.exchange` takes "the handler of the API" as an ordinary value, with a row variable for the effect that it removes, so it works for every API without naming one.

So the part that knows the operations is written once, in the shared package, next to the effect: a sum type with one variant for each operation, a handler function `through` with one clause for each operation, a function `serve` with one branch for each call, and an `Api` value with a path and a version. For `Notes` this is `examples/notes_remote_shared/src/calls.ast`, 47 lines with comments, about four lines for each operation. The compiler checks it: `through` needs a clause for every operation (`[EFF-39]`), `serve` a branch for every call, and the types of the clauses have to fit. What it cannot check is that a clause sends the variant of its own operation and not another one with the same types.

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

Code that is not a page, such as a program that calls a service or a test, uses `through` directly: `calls.through(fn(call) remote.send(api, address, call), work)`. A problem on the way then ends the code under `through`, as a failed connection would.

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

A page that gets one of the last rows shows a message about data, which is wrong: the data is fine, and the page is old. So every request carries the header `api-version` with the version of its `Api`, and the service answers a different one with 409, which the page reads as `OtherVersion` and shows as "Load the page again". A request without the header, as from `curl`, is not checked. The version is text in the shared package, which people change with every change that an older caller cannot use. With `deriving (Remote)`, the compiler could make it from the declarations instead, so that it cannot be forgotten.

## Who may call
The effect of an API says nothing about HTTP. The service learns about the request through a second effect, `Caller`, which `remote.answer` handles around each call: `Caller.header(name)` gives a header, and `Caller.deny(reason)` stops the call with 403, which the caller sees as `Denied`. The service installs its handler of the API inside the function that it gives `remote.answer`, once for each call, so that the clauses of the handler reach the `Caller` of that request:
```ml
remote.answer(calls.api(), request, fn(call) serving { calls.serve(call) })
```
Today `routes.ast` of `examples/notes_api` checks nobody, and neither does the new one. A test of `[PRG-22]` shows a handler that lets only a caller with the right header add a note.

## What was considered and not chosen
- **Only data types for calls, with one function for each side written by hand in each program.** It is what `std/remote` asks for, but in one place: the shared package. Written in each program, it is the duplication that was there before.
- **A schema language,** such as OpenAPI, Protocol Buffers, or GraphQL. It is a second language for types that Asterion already has, and needs a tool that writes code from it in a build step.
- **Generated clients** from such a schema or from the service. Generated code is read by nobody and goes out of date, and a build step is one more thing to run. Here the only thing that is written for each operation is checked by the compiler like all other code.
- **A handler written generically in the library.** Not possible without effects as type parameters or reflection, which would be a large change to the language for this one use.

The difference from tRPC, server functions, gRPC, and generators of OpenAPI: one declaration that the compiler already checks, no generated files, no schema, no build step, and the transport is a handler that can be swapped. HTTP with JSON is the first one. A binary encoding, one connection for many calls, or a test double later do not touch the page or the service.

## What it costs
- The four declarations next to the effect, about four lines for each operation, until `deriving (Remote)` writes them.
- The operation's name is a variant, so a variant and a type in the same scope can have the same name: `NotesCall.Stats` and the record `Stats`. Code then writes the name of the type of the variant.
- An effect in the shared package with the same name as a type of the page clashes. In the copy of the page, the type `Notes` of the model became `NoteList`.
- A result of an operation that can fail is a `Result` inside the `Result` of the call, in a page message. The page has a function `either` that makes one `Result` with both kinds of problems.
- The code of `exchange` runs twice. It is cheap, but code that only reads a value in the second run sees the answer; there is nothing else for it to do.

## In numbers
In the copy of the example (`examples/notes_remote_*`):

| | Before | After |
|---|---|---|
| The page's calls (`api.ast`) | 91 | 55 |
| The service's routes (`routes.ast`) | 217 | 93 |
| The calls in the shared package (`calls.ast`) | | 47 |

The old `routes.ast` also has `/import`, about 55 lines, which the copy leaves out because it is a call to another server and not part of the page. In the new files, nothing is about URLs, methods, status codes, or JSON except the 7 lines of `route` that hand a request to `remote.answer`. The 55 lines of the page are its words for problems and the command around `exchange`. The service's 93 lines are its real code, the counter of requests, and the log, which were there before. With `deriving (Remote)`, `calls.ast` goes away.

## What is left for later
- **`deriving (Remote)` on an effect.** The compiler would write the type of calls, `through`, `serve`, and the version from the effect, and check that it has no type parameters and that every type implements `Codec`. Today the parser accepts `deriving (...)` after an effect and the resolver ignores it, without the message "not supported yet" that `[PAT-17]` asks for. The work, in steps:
  1. Report a `deriving` clause on an effect: anything but `Remote` is an error, and `Remote` on an effect with type parameters is one. About 60 lines and three tests.
  2. Names for what is made, as `Notes.Call`, `Notes.through`, and `Notes.serve`, which needs names under an effect, which do not exist; operations with these names are then an error. About 120 lines in the resolver.
  3. The signatures of the type and the two functions, with a row variable. About 100 lines.
  4. Their code, as the code of `deriving (Codec)` is made in `derive/json.rs`: a `handle` with one clause for each operation, and a `match` with one branch for each call. About 200 lines.
  5. The version as a hash of the effect's surface: the names of the operations and parameters, and the types with their fields and variants. About 80 lines, without a new dependency.
  6. Rules and tests: about 200 lines.
  This is about 600 lines of the compiler in the resolver, so it is not part of this step.
- **Time limits, request IDs, retries, logs of all calls, and `Secret[T]`** (`RMT-04`, `RMT-05`, `RMT-09` to `RMT-11`). A `send` can add a time limit with `async.timeout`, and the service can log in its route; nothing more is decided.
- **Streams and pushing from the service,** as a list that updates while it is shown. Not in this step. The design leaves room: an operation could give a stream of values, which the service writes as a response in parts (`[PRG-19]`, `text/event-stream`), and which the page reads with `Http.read`; a page would need a command that gives a message for each part. Channels between tasks (`later/tasks.md`) are not needed for one stream. No status or path of today would change.
- **A check of compatibility across versions** (`RMT-13`): the comparison of `[PKG-14]` could say which changes of an effect break older callers, and change the version only for those.
- **`GET` for operations that only read** (see "The wire").

## Reconsider if
- `deriving (Remote)` is built: the shared package then loses `calls.ast`, and the rules of `[PRG-20]` about it describe what the compiler writes.
- A program that is not a page needs to call another service in many places: `through` around all of its code may then be too coarse, and a failure on the way should be at the place of each call, as `RMT-02` wanted.
