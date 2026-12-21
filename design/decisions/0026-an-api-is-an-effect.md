# 0026 — An API is an Effect

**Date:** 2026-12-19

**Later:** pages are written as components ([0028](0028-components.md)). The runners with a model, messages, and commands that this record names (`ui.run`, `ui.run_page`, `ui.call`, and `Cmd`) are gone.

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
- **A test runs the page's code against the service's real handler** in one process: through calls that are encoded and decoded, through the whole update loop of the page with `Http` answered by the service's function (`remote.service`), or with no calls at all, because without the handler of calls the same code simply runs against the service's handler of `Notes`.
- **Two kinds of failure stay apart.** A failure of the service's code is in the type of the operation (`does Fail[NoteProblem]`, `[EFF-44]`), and reaches the caller as the failure of that one call. A problem on the way is a `CallProblem`, one fixed type of the library for every API: `Unreachable`, `OtherVersion`, `Denied`, `Refused`, `Unreadable`.

### What the library does, and what the compiler writes
A library cannot write a handler for an effect that it does not know. An effect is not a type parameter, and there is no reflection, so `handle body() { ... }` needs the name of every operation. Row variables go a long way, though: `remote.exchange` takes "the handler of the API" as an ordinary value, with a row variable for the effect that it removes, so it works for every API without naming one.

So the part that knows the operations is written next to the effect, by `deriving (Remote)`: a sum type `NotesCall` with one variant for each operation, a handler function `Notes.through` with one clause for each operation, and a function `Notes.serve` with one branch for each call. `[PRG-20]` defines them as the same as declarations that a person writes, and a package may still write them by hand. The compiler writes them as that text, about four lines for each operation, and parses it, so every later step treats them as any other code, and `[EFF-39]` and the check of `match` check them as well. Each part of the text that stands for a part of the effect keeps the place of that part, so that a type without `Decode` is reported at the operation that sends it, and everything else is found at the word `Remote`. The editor shows them when a name refers to them, but not in the outline of the file, and the package surface (`[PKG-14]`) writes the type of the calls as a fixed text, so that a change of the effect is one change.

The functions are named after the effect, as `Notes.through`, which `[EXP-40]` already reads as "the function of the module of the effect", so that two effects of one module can both have them, and nobody has to import them by name. The type of the calls has an ordinary name, `NotesCall`, because a type under the name of an effect would need a new kind of path in types and patterns for this one use. The code that is written names every variant with its type, as `NotesCall.Stats`, so a variant may have the name of another type of the module. In it, `remote` is always `std/remote`, except in the types that it copies from the effect, so a module needs no import of `std/remote` for it, and may use the name `remote` for something else.

What cannot be written is an error at the operation: type parameters, a `local` parameter or a function, failures of more than one type, the names `through` and `serve`, two operations with the same variant, and a type without `Encode` or `Decode`. Other effects than `Fail` are already an error of `[EFF-44]`.

`Api`, the path and the version, stays a function that a person writes, one line next to the effect. `deriving (Remote)` takes no path and no version: a version in a list of derived traits is easy to overlook when the effect changes. It takes the names of the operations that only read (proposed, added later, see "Care for calls").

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
  call(fn() Notes.list(query), fn(result) Listed(query, result))
}
```
`call` is five lines of the page around `ui.call`, which is `remote.exchange` with the request in a command (see "The call site" below). A test compares the call: `call_of(cmd) == List { query: "" }`. Running the code twice is safe because it is a function that only makes the call. A body that makes no call is a panic, and a second call gets `Unreadable`.

Code that is not a page, such as a program that calls a service or a test, uses `through` directly: `Notes.through(fn(call) remote.send(api, address, call), work)`. A problem on the way then ends the code under `through`, as a failed connection would.

### The call site (proposed, added after review)
A review of the design named the call site of the page as its weakest part. It was
```ml
api.call(fn() try Notes.add(draft), fn(result) Added(api.either(result)))
api.call(fn() Notes.list(query), fn(result) Listed(query, api.only(result)))
```
with a thunk, a callback, a `Result` inside a `Result`, `try`, `either`, and `only`, and every page wrote its own module for them (`api.ast` of `examples/notes_web`, 64 lines: `Problem`, `describe`, `call`, `listen`, `either`, `only`). Now it is
```ml
call(fn() Notes.add(model.draft), Added)
call(fn() Notes.list(query), fn(result) Listed(query, result))
```
and `api.ast` is gone. What was decided:
- **One problem type, in the library.** `std/remote` has `Problem[X] = OnTheWay(CallProblem) | Refused(X)`, and `exchange` catches the failure `Fail[X]` of the operation itself, so the message gets `Result[T, Problem[X]]` and nobody writes `try`, `either`, or `only`. `exchange` changed instead of getting a second function beside it: every page wants the flat form, and one way to make a call is enough.
- **One function for both kinds of operation.** The body has the row `(Fail[X], R)`. A body that cannot fail has no `Fail` there, and `[EFF-09]` lets it in; the type of `message` then decides `X`, which is `Never` in the message of the page, as `Counted(Result[Versioned[Stats], Problem[Never]])`. That says honestly that the service cannot refuse, and needs no second name such as `call_failing`. A `message` that leaves `X` open, such as a function generic over it, is an error where `X` cannot be decided; no page needs one. For it, `Never` implements `Eq` now, as it already implemented `Display` and `Debug` (`[TYP-04]`), so a message with `Problem[Never]` derives `Eq`.
- **Where the helper lives: `ui.call(api, through, body, message)`, and one function in the page.** `std/remote` cannot know `ui`, so `ui.call` and `ui.listen` put what `exchange` and `listen` give into a `Cmd` and a `Sub`, and a page writes one function of five lines that fixes `api` and `through` for its API. The other way, a bundle of `api` and `through` that `deriving (Remote)` writes, as `ui.call(Notes.remote, ...)`, cannot be a value: `through` is generic over the result and the row of its body, and a field of a record holds one type, so a bundle would fix the result of one operation. It can be functions: `deriving (Remote)` could write `Notes.exchange(body, message)` and `Notes.listen(body, message)` around `remote.exchange(api(), Notes.through, ...)`, if it takes the convention that the function `api` of the module of the effect is the one, which a service needs anyway. That removes the function of the page as well, for about 60 lines in `derive/remote.rs`, a message for a module without `api`, and a rule. It is left for later: the page's function is five lines, written once, and the convention ties `deriving` to a name that a person writes.
- **The texts.** `Problem[X]` implements `Display` when `X` does, with the plain texts of `CallProblem` and of `X`. The page keeps its own words in `describe` and `on_the_way` of `app.ast`, as "Load the page again to use it" for `OtherVersion`, which its tests pin; a page that does not care uses `Display`. A `Lost` of a stream has a `CallProblem`, so `on_the_way` takes one, and the page tells `OtherVersion` apart with one pattern.
- **No labels.** The language has labelled arguments (`[EXP-08]`), and `call(body: fn() Notes.add(draft), message: Added)` works, but the call reads well without them: the operation comes first and the message after it.
- **No helper for each action.** With `call`, each call is one line in `update`; a function such as `add(draft)` around it would be one more name for the same line. `load` and `count` stay, because several messages use them.
- **The versions of a live value stay as they are.** `remote.loaded`, `changed`, and `is_current` are what the page decides about the order of answers and changes, and the page applies the changes with its own `apply`, so a helper that pairs "load" and "changes" would need that function and the list as arguments and would hide only two `match` arms.
- **Tests.** Every test of `notes_web`, `notes_api`, and `ui` keeps its assertions. The page's tests still compare calls as data and run the whole loop against the service in one process.

## The wire
- **One request for each call:** `POST <path>/<operation>`, such as `POST /api/notes/list`, with the arguments as a JSON object by the names of the parameters: `{"query":"tea"}`. The operation's name is the variant's name in lower case with `_` between words. The result is the JSON of the value. So it works with `curl`, and each operation has its own line in the log of the service.
- **Status codes:** 200 with the result, 422 with the operation's own failure, and 400, 403, 404, 405, and 409 with `{"problem": "..."}` for calls that the service refused before its code ran.
- **`POST` for every operation, and `GET` for one that only reads** (proposed, added later, see "Care for calls"). A call with `POST` stays valid for every operation.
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

The version is text in the shared package, which people change with every change that an older caller cannot use. It is not a hash of the effect and its types that the compiler makes. Such a hash changes with every change, also with the first rows of the table, which an old page can use: each deployment would then tell every open page to load again, and people would learn to ignore it. And it cannot see a change in meaning that keeps the types, as a field that now counts in cents. So a person writes the version, and a check that knows the table tells the person when it has to change (`[PRG-25]` to `[PRG-27]`, below).

## The check of the version
Added later, as `[PRG-25]` to `[PRG-27]`. Before it, the version was a text that a person had to remember to change, and a change that breaks an open page without a new version was found only when the page failed.

- **A description that can be compared.** `asterion api describe` writes what of each effect with `deriving (Remote)` reaches the other program: one line `api` with the path and the version, one line for each call, and one for each type that the calls reach, however deep, sorted, so that a change of the API is a change of a few lines in a diff. Fields and variants are sorted, because JSON finds them by name. Types of the standard library are only named, because their JSON is fixed. A field that may be missing has `?`. It is text and not JSON, because people read it in reviews; a small reader in the compiler reads it back.
- **The accepted API is a file in the repository**, `api.lock` next to `asterion.toml`, which `asterion api accept` writes, as `asterion.lock` is written by a command and kept with the code.
- **The comparison is not the one of `[PKG-14]`.** That one is about code that imports the package, where an added operation breaks every handler. Here it is about two programs that were built at different times, where an added operation breaks nobody who was there before. Both share `View` of `surface/public.rs`, which names a declaration with its module and finds the signatures of the compilation. The description has its own walk from the operations to the types that they reach, because it describes only those, and in more detail than the public declarations: fields that may be missing, variants as tags, and the function that checks a type.
- **The comparison reads instead of comparing text.** One rule gives the whole table: the side that reads a value has to read what the other side writes. The service reads the arguments, and the caller reads the result, the failure, and the values of a stream. A record reads another if each field that it needs is there or may be missing; a sum type reads another if it knows every variant that the other can send; a number type reads one with fewer values whose JSON is a number too; `Option[T]` reads `T`. A type of the package matches by what it consists of, because its name is not sent, so renaming a type changes the description and breaks nobody.
- **Two directions, one version.** An older caller, such as a page that stayed open, meets the updated service; a newer caller, such as a page that was loaded after the update, can meet a copy of the service that is not updated yet. Only the first needs a new version. A page reloads on `OtherVersion`, and a page can stay open for days; a service cannot reload, and the time in which a newer page meets an older service ends when every copy is updated. If the second direction needed a new version too, every added operation would make every open page load again, which is what a hash would do. So `check` lists what newer callers cannot use with the advice to update the service before its callers, and requires another version only for older callers.
- **`check` fails on every difference.** A difference that needs no new version still needs `accept`, so that `api.lock` is the API that was released. If `check` passed with such a difference, `api.lock` would go out of date without anyone seeing it, and a later change would be compared with an API that no caller has: an operation that was added and released and then removed again would not be seen as removed. `accept` is one command, and its diff is one line for each change, so the cost is small.
- **`accept` refuses a change that older callers cannot use while the version stayed**, so that the check cannot be passed by accepting. A person who knows that no older caller exists, as before the first release, removes `api.lock`, which a review sees.
- **What a function that checks a type accepts cannot be seen in the types.** `Decode(quantity)` that goes from 1 to 99 to 1 to 9 refuses what an older caller sends, and nothing in the types changes. The description has a hash of the tokens of the function, so a change of its code shows up, and formatting and comments do not. The check cannot say whether it accepts less or more, so it asks a person to look, and needs `accept`, but no version. Functions that it calls are not part of the hash: following them would mean the hash changes with code that has nothing to do with the API, as a helper for text, and a person who changes such a function still sees the API in the review. A type whose JSON is written by hand gets the same treatment.
- **The path and the version are read from the code without running it.** `api` is a function, so that a program can use it as a value. The check reads its body only if it is the literal `Api { path: "...", version: "..." }`, as everyone writes it; otherwise the description has `?` and says why. Then the check cannot see whether the version changed, so every change that older callers cannot use is an error. Requiring that shape as a rule of the language would be a rule that only one tool needs, so it is not one.
- **A build warns.** `asterion build` and `asterion test` compare with `api.lock` when there is one, and warn about each change that older callers cannot use while the version stayed. They do not fail, so that work in progress is not stopped; it is the cheapest moment to hear about it. `asterion api check` is what fails, before a release and in the checks of a repository.

What it costs:
- Every change of an API needs `accept`, also one that every caller can use.
- The description names the types with their modules, so moving a type to another module changes many lines, and breaks nobody.
- A path or a version that is computed cannot be checked.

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
- A result of an operation that can fail was a `Result` inside the `Result` of the call, in a page message, and each page had a function `either` that made one `Result` of them. Now `exchange` makes it, with `Problem[X]` (proposed, after review; see "The call site").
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
- **`remote.Call` (proposed, added after review).** `answer` must refuse such a call before the code of the service runs, because the clause of the operation subscribes, and only the code that `deriving (Remote)` writes knows which operations give a stream. So it also writes `impl remote.Call for NotesCall`, whose `gives_stream` says so, and `answer` needs `C: Call`. A type of calls written by hand adds `impl remote.Call for NotesCall {}`, as four tests of `[PRG-20]` to `[PRG-23]` now do. Not chosen: running `serve` and closing the stream at once, which still runs the clause; and a list of the names of such operations in `Api`, which a person would keep in step with the effect by hand.
- **No `Fail` on such an operation.** `deriving (Remote)` reports it. A problem before the first value is a refusal, which reaches the caller as a `CallProblem`; one after it ends the stream. A failure in the type of each value would mean a `Result` for every value that no caller can handle in a better way.
- **What cannot be derived.** A `Stream` as a parameter (the page cannot send one), and a `Stream` inside another type (it is the whole answer, never a part of one), each with a message at the operation.
- **Publishers.** `std/async` has `publisher`, `subscribe`, `publish`, and `subscribers` (`[EFF-48]`), and `try_send` (`[EFF-23]`). `publish` never waits: a subscriber whose channel is full is closed and dropped, so a slow page loses its stream and loads the list again, and cannot hold up the service. The channels of subscribers belong to the scope of the publisher but put nothing into it, so a page that leaves keeps nothing there; when the request of a page ends, its task is cancelled, the stream is closed, and the subscription with it.
- **The page.** `update` stays pure: `remote.listen` gives the request and a function that makes a message of what the page hears, `Opened`, `Next(value)`, `Ended`, or `Lost(problem)`, and `ui.run_page_subscribed` keeps open the streams that `subscriptions(model)` asks for. Two subscriptions are the same stream when their requests are equal, because the arguments of the call are in the request, and a key written by hand could be forgotten. A stream that ended counts as open until the model stops asking for it, so `update` decides when to listen again, with `ui.after`; the notes page waits two seconds. `Opened` is a message of its own so that the page loads the list after the subscription exists and misses no change.
- **A search.** Without a search, the page puts a changed note into its list and takes a deleted one out. During a search, a new or changed note loads the list for the search again, because only the service knows what matches, and a stream for each search would open a connection for each key that is typed.
- **Versions (proposed, added after review).** The answer of a load and a change come on two connections, so a change that the service made just after it built the answer could come first, and the older answer then hid it until the next change; during a search, the answer of an older load could hide that of a newer one in the same way. The service now numbers its changes, a list and the stats carry the number at which they were made (`Versioned[T]`), and the page keeps a `Live[C]` of `std/remote`, which says whether an answer is stale and which changes that came first to apply on top of it (`[PRG-24]`). It is in the library and not in the notes example, because every page that loads a value and listens to its changes has the same problem, and the rule fits in four small functions with no clock: versions within one run of the service, which go up by one with each change, and a new start whenever the stream opens again, because a service that started again counts from 0. The service reads the version before it builds the list, so a list is never older than its version, and a change that is in the list comes again on the stream, which is harmless because a change says how a note is now. Not chosen: one stream that sends the whole list first and then the changes, which would make the list an event and need a second type of event, and would send the whole list again for every search; and times instead of numbers, which two machines do not agree on.
- **Tests.** `remote.api_service(api, serve, body)` answers `Http` in one process, streams included, so a test of a package runs a page that listens against the code of the service without a network; `examples/notes_api` has one where one page adds and deletes and another sees both.

In numbers, with the service on one core (Node 26): 1,000 open streams of the notes service took 85 kB each, used no processor while quiet, and one change reached all of them 170 ms after the request that made it.

Where the memory of an open stream goes (proposed, measured after review: 1,000 streams, the heap after two full collections, and heap snapshots before and after): Node itself keeps about 6 kB of heap for a response that stays open (`ServerResponse`, `Socket`, the parser), and 29 kB of resident memory with its buffers, measured with a server of plain Node. An Asterion service that only sends the head and waits keeps 20 kB of heap: the task of the request with the frames of every function that waits (each a generator with its registers and context), and the objects of its handlers. The notes service keeps 31 kB: 11 kB more for `std/remote`, of which the heartbeat, a time limit for each wait with its scope, task, and timer, is 2.7 kB, and the rest is the deeper stack of functions that wait and their closures. The resident memory is two to three times the heap, and varies by 30 kB between runs. Nothing of it is large on its own: making it smaller means fewer frames for a task that waits, which is a change of the runtime for every program, not of streams. The page and the service each grew by about 30 kB, and a program that uses no stream is byte for byte as before, because `try_send` and publishers are their own part of the runtime (`[PKG-23]`), and the runner of the pages has a loop of its own for streams.

What it costs:
- The caller reads what has arrived, up to 64 kB at a time (proposed, changed after review; it read one byte at a time before). A `Stream` value cannot change, so the bytes that came after an event wait in the runtime behind the `http.Stream` of the body (`http_kept` and `http_keep`, two functions of the runtime that only `std/remote` uses), which also works for a body that a handler of `Http` gives. 10,000 events of 200 bytes, service and caller in one process on one core: `next` 4.8 s before and 1.5 s after, `follow` 4.2 s before and 0.9 s after. An event of more than 1 MiB is refused. A body that ends in the middle of a line is `Unreadable`, not the end of the stream, since a service that ends a stream ends it between events; a last event whose lines end is still a value (proposed, after review).
- A browser opens at most six connections to one address over HTTP/1.1, and an open stream keeps one. A page should have one stream, and many tabs of one page share the limit: with six tabs open, the calls of all of them wait. HTTP/2 does not have it. `[PRG-24]` says so (proposed); see what is left for later.
- `Stream` has the same name as the `Stream` of `std/http`, which reads a body in parts. A file that needs both imports one by its module.
- `Answer` derived `Eq`, so `Stream` had an `==` that was `false` for a stream and itself. Now neither has `Eq` (proposed, changed after review): an answer that holds a connection is not a value to compare. The tests of `[PRG-21]` compare the result of `read` with `.err()` and a `match` instead of `==`.

## Values that a check refuses
Added later (proposed): a form with several fields shows each problem beside its field, on the page before anything is sent, and again when the service refuses a value that the page did not check, or checked with an older function.

- **One check, in the shared package.** A rule of one value is an `opaque` type with a checking decoder (`[MOD-21]`): `Title`, `NoteText`, `Quantity`. The page calls the same function per field (`try notes_shared.title(draft.title)`), and can only build the input of the call from values that passed, so no call leaves with a field that the service would refuse. The service needs no code of its own: the decoder refuses the value before its code runs.
- **The page checks with `try` and a record of its errors, without a helper.** Both forms were written twice: with `try` and a record `{ title: Option[String], text: Option[String] }`, and with an effect that collects `{ at, reason }` and a handler that resumes after a wrong field. The effect saves no line: after a wrong field there is no value to go on with, so its `field` gives an `Option`, and the body combines `Option`s as the other one combines `Result`s. Its result is a list of places that the view has to search, where a record has a field for each input that the compiler checks. Effects pay where a problem must travel through calls that do not know it; a form is flat.
- **The error of a check is the text of its `Display`.** `[MOD-21]` already allows any `X: Display`, so a package that words its problems on the page makes `X` data. The notes and the shop keep `Fail[String]`: one language, and the shared package is the application's.
- **A refused value is data on the wire, beside the text.** `DecodeError` has `at`, the place as a list, and `by_check` (`[TYP-56]`). The answer 400 keeps `problem` with the whole text, and has `invalid` with `at` and `reason` only when a check refused the value, so an older caller reads the same `Refused` as before, and a call of the wrong form, which a person or an older program caused, stays `Refused`: `api check` and its table are unchanged.
- **`CallProblem` gets `Invalid { at, reason }`; `Problem` does not.** Every caller can meet it, also one that uses `through` directly, so it is in `CallProblem`. A second `Invalid` in `Problem` would be the same fact in two places, and every `match` would have a case that cannot happen. A page writes `OnTheWay(Invalid { at, reason })`; `OnTheWay` now means "the call itself did not work", which its comment says.
- **`Problem.Refused(X)` is `Failed(X)`.** `Refused` was a variant of both `Problem` and `CallProblem`, with different meanings, and `Failed` names what `Fail[X]` of the operation declares. The other one stays `Refused`, the name of what a status says.
- **No library type for a list of field problems in 422.** A failure that the operation declares about fields needs a rule of the application, such as a title that another note has already; no program here has one, so each application declares its own type when it does.

## What is left for later
- **What "Care for calls" leaves out:** a time limit that the service learns, so that it stops work that nobody waits for; a time limit for opening a stream; a `request-id` from `remote.send` and on the answer of a stream; answers that a service remembers by the `request-id`, so that a call that changes something can be sent again safely (`RMT-09`); one place that observes every call without code of the service (`RMT-10`); `Secret[T]` (`RMT-11`); and who decides how long an answer of a read may be kept.
- **Calls of a page without a function of the page** (proposed, after review): `deriving (Remote)` writes `Notes.exchange` and `Notes.listen` with the `api` of the module, and `ui` takes what they give, so that a page needs no function of its own for its calls (see "The call site").
- **One connection for the streams of a page and its tabs** (proposed, after review). Two ways, both larger than the rule that says the limit: (a) the page opens one stream for each API, and the derived code sends the values of several operations over it, each event with the name of its operation and of the subscription, and asks the service to add and drop subscriptions with ordinary calls. It needs a second kind of call (subscribe to this, on that connection), and the service must keep the subscriptions of a connection. (b) The tabs of one page share one stream: one tab listens, and hands what it hears to the others with a `BroadcastChannel`; when it closes, another one takes over. It needs foreign code in `ui` for the channel and for choosing the tab, and the tabs must agree on the version of the API. Serving the page over HTTP/2, which a proxy in front of the service can do, removes the limit without either.
- **A name for `Stream`** (open). It reads well in an effect, `fn changes() -> Stream[Change]`, and the other names are worse: `Values[T]` is the name of a variant of `Answer`, `Feed[T]` and `Updates[T]` say more than it is. Its cost is that `std/http` has a `Stream` too, so a file that uses both imports one by its module. Recommended: keep the name.

## Care for calls
Added later (proposed): a review of the design listed what the protocol and the runtime still lacked. Every call was a `POST`, so nothing could be linked or safely sent again; a call of a page had no time limit, so a service that took the connection and never answered left the page waiting forever; nothing tied a problem that a person saw to a line of the log; and nothing protected the page from breaking, because the scripts that drove it in a browser were not in the repository. What stays as it was: HTTP is not in the effect, nor in what a person writes; no call is sent again blindly; `update` stays pure, with commands as values; and there is no new syntax but one list of names where the grammar already had one name.

### Operations that only read
**The mark.** Four ways were weighed:
- (a) A word on the operation, as an attribute. The language has none, and `design/later/` has none: a system of attributes for one use is a large change of the language, and the next use would want another kind.
- (b) A second effect, with the reads in one and the writes in the other. It needs nothing new, but it splits what belongs together: a page then has two handlers, two functions for its calls, and two lines in `api.lock`, and whether `list` only reads is not a property that should move it into another API.
- (c) The type, as "a handler that needs no write". It cannot be known: the effect says what the caller may ask, and the handler of the service is code that the shared package does not see.
- (d) Names after `Remote`: `} deriving (Remote(list, stats))` (chosen). The grammar of `deriving` already had one name in `( )` after a derived name, as in `Decode(parse)` (`[MOD-21]`). For an effect it now takes a list: about 20 lines of the parser and 5 of the formatter. A type still takes one name, so `Decode(a, b)` stays an error. The compiler checks that each name is an operation and is there once, the description shows the mark, and `api check` knows what it means for callers.

No label, as `Remote(reads: list, stats)`: it would be the only labelled argument after `deriving`, a piece of syntax for one use. Its cost is that a person has to learn what the names after `Remote` are; the error for a wrong one says it. An operation that gives a stream is not a read unless it is named, although it only reads by its nature: making it one without its name would change the request of every stream there is, and a newer page would get 405 from every older service that nobody had marked.

The derived code implements `reads(operation: String) -> Bool` of `remote.Call`, a function of the type and not of a call, because the service decides the method before it reads the arguments: a `GET` of `add` without arguments has to be 405, not 400 for a missing title. So `request`, `send`, `exchange`, `listen`, `call_of`, `answer_in_parts`, `api_service`, `ui.call`, and `ui.listen` need `C: Call`, which every type of calls already had, derived or by hand.

**The wire.** `GET <path>/<operation>?<name>=<JSON>&...`, each parameter by its name, with its JSON in `%` codes: `GET /api/notes/list?query=%22tea%22`. Not chosen:
- One value `args=<the JSON object>`: exact as well, but longer and harder to read in a log, and the names of the parameters are no longer names of the query.
- The text of a value without its JSON, as `?query=tea`: the service could not tell the text `3` from the number `3` without the type, and it would be a second encoding of every value next to JSON.

A URL of more than 8,000 bytes is refused by many servers and proxies, so a read with such arguments is sent with `POST`, which the service takes for every operation. The service answers `GET` with `cache-control: no-store`: a copy of an answer that a browser or a proxy keeps would be older than the changes that the page gets on its stream, `remote.loaded` would call it `Stale`, and the page would show nothing new until the next change. Who decides that an answer may be kept, and for how long, is not decided: the handler cannot, because HTTP is not in the effect, and a function next to `api()` is for when a program needs it.

The service checks the version before the method, so an older caller that sends `GET` for an operation that no longer only reads gets `OtherVersion` and loads again, instead of `Refused`.

**Compatibility.** Marking a read: an older caller sends `POST`, which works; a newer caller sends `GET` to an older service, which answers 405, `Refused`. It is a change for newer callers only, so it needs no version, and the service is updated first. Removing the mark: an older caller sends `GET`, which the service answers with 405, so the version changes. `api describe` writes `read list(...)` instead of `call list(...)`, so the mark is one changed line in a diff of `api.lock`.

### Time limits
**Where the limit is.** On the command of the page: `Send { request, answer, limit }` of `ui`, 30 seconds unless `ui.within(limit, cmd)` says otherwise, so a page that wants another limit for one API sets it in its one function for the calls. Not chosen:
- A field `timeout` of `Api`: every `api()` of every program would change, `api describe` reads that function as a literal, and how long to wait is a matter of the caller, not of what goes over the wire.
- A limit in `remote.send`: its row has no `Async`, and adding it would change every program that calls it. Code that is not a page and waits puts `async.timeout` around `through`, which it can do today.
- A limit for every command applied by `ui` without a way to change it: an import that takes a minute would need its own path.

A stream has no time limit: it is open as long as the page listens, and the service sends a heartbeat (`[PRG-24]`).

**The problem.** `answer` gets the `HttpError` `TimedOut("no answer within 30s, request <id>")`, which `remote.read` makes `Unreachable`. Not a new variant `TimedOut` of `CallProblem`: it would break every `match` on `CallProblem`, in every page and every test, and a page does the same for both, says that the service did not answer and offers to try again. The text tells them apart for a person.

### Sending again
Nothing is sent again by itself. A read may be: the page returns the same command again, as the notes page does with "Try again", or after a while with `ui.after`, as it already does for its stream. A call that changes something may have been done by the service although no answer came, so it is not sent again by `ui`; the page shows the problem, and a person decides. Sending such a call again safely needs a service that remembers answers by request (`RMT-09`), which is for later.

### Request IDs
A page in a browser gives each request of `Send`, and each request that opens a stream, the header `request-id` with 16 random hex digits, from the random source of the browser, when `run` sends it. `update` stays pure, and `perform` and `play` add none, so a test under `async.simulate` sees the same requests in every run, and a subscription is still compared by its request without the header. The service sends the header back on every whole answer, if it has 1 to 64 letters of English, digits, `-`, or `_`, so a log can show it as it is. The text of `TimedOut` names it, so a person who reports what the page says gives what finds the call in the log. `remote.send` adds none: it has no source of random numbers, and nothing yet needs one there.

**Observing calls.** An effect `Observed` that `remote.answer` performs for each call would be in the row of `answer`, and every service would have to handle it: the language has no default handler, so it cannot cost nothing and need no code. Instead, `remote.operation_of(api, request)` gives the name of the operation, `remote.request_id(request)` the request ID, and the status of the response is the outcome. The log of the notes service has them:
```text
GET /api/notes/list 200 1ms list request 9a192a3e668c5079
```

### A test in a browser
`compiler/crates/asterion-cli/tests/it/files/system/web_server/notes_page.mjs`, 253 lines with no packages, drives the notes page in headless Chrome over the DevTools protocol: two tabs load the list (with `GET`), a form with two wrong fields shows both reasons and sends nothing, a note is added, found, changed, and deleted, the other tab sees each change without loading again, the service is stopped and started again and both tabs listen again, the log has a call with its `request-id`, and the consoles have no errors but those that the stopped service causes. It chooses its ports at run time (Chrome writes its own port into its profile), stops what it started also when a step fails, and takes about 3.5 seconds. `notes_page.rs` copies and builds the examples and runs it. Node is needed by many tests; Chrome is the first tool of the tests that may be missing, so without `ASTERION_CHROME` or `google-chrome`, `chromium`, or `chromium-browser` on the `PATH` the test passes after one line that says that it did not run and how to make it run. It writes that line, or the time it took, into `target/tmp/browser-test.txt`, and `just test`, the last part of `just check`, prints the file at its end, so that a test that did not run never looks like one that passed.

### What it costs
- The grammar has a second form of names after a derived name, for one use.
- A newer page meets an older service with 405 for a read that was marked, until the service is updated.
- `Cmd.Send` has a third field, so a pattern that names its fields names `limit` as well; four tests and two examples changed.
- A stream has no time limit and its answer has no `request-id`; `remote.send` sends none.

## One phrase for each side (proposed, added after review)
A review of a service that calls another service (`examples/orders`, which calls `examples/stock`) found it hard to read. With the long form, its function for a request was
```ml
let to_stock = fn(call) remote.send(stock_api.api(), stock_url, call)
let answered = try Stock.through(to_stock) {
  remote.answer(orders_api.api(), request, fn(call) taking.taking_orders { Orders.serve(call) })
}
```
A person assembles a call from the parts that the library is built of: `through`, `send`, `serve`, `answer`, an `api` value, and a `fn(call)` around each handler. The names do not say which way they face, and the outgoing part is around the incoming one. Writing the example showed more places where it hurt:
- `Stock.through` needs a `send`, which needs `stock_api.api()`, which the program must import and name although the effect knows its API.
- `remote.answer` takes `Orders.serve` and the handler of the service separately, and they are joined by a `fn(call) handler { Orders.serve(call) }` that only plumbs. The notes service had the same line, with `answer_in_parts` because one operation gives a stream; changing an API by adding a stream changes this line.
- The obvious shape, `Stock.through` around `http.serve`, as one would install any other handler of the program, ends the server at the first call that does not reach the stock service: the `CallProblem` is raised by the clause of `through`, outside the task of the request, so it is not the failure of that request that `http.serve` answers with 500. In a run, the first order after the stock service stopped got no answer at all (`curl` said "empty reply from server"), and the program ended. Nothing in the types warns about it, since the failure is in the row of `main`.
- A call to another service had no time limit; a page had one in `ui`.
- A plain-text 503 reaches the caller of the order service as `Refused` with the text "the service answered 503", without the reason, because `read` takes the text from `{"problem": ...}`.

There are only two things to say: "that effect is answered by a service over there", and "this request asks for my effect; answer it with my code". So `deriving (Remote)` writes four more functions next to `fn api() -> Api`, each a line of the long form with `api()` and the handlers filled in (`[PRG-20]`):
```ml
fn answer(request: Request) -> Response does Http, Async, Env, Book {
  let answered = try Stock.at(stock_url()) { Orders.receive(request, taking.taking_orders) }
  match answered {
    Ok(Some(response)) => response
    Ok(None) => http.response(404, "not found")
    Err(problem) => remote.unavailable(orders_api.api(), request, problem)
  }
}
```
What was decided:
- **Where `at` goes: around one request, inside the function of `http.serve`.** Both places were written and run. Around `http.serve`, `main` reads well ("the stock is over there; then serve"), but one outage ends the server, as above. Inside the function for a request, it installs one handler for each request and opens no connection until an operation is called (not measured), the failure is the failure of that request, and `answer` turns it into 503 with `remote.unavailable`. `main` stays what it is for any service: start what it keeps, and serve. Not chosen: a `CallProblem` at the place of each call, as `RMT-02` of `later/` wanted. An operation declares one `Fail[X]` (`[EFF-44]`), which is the failure of the service's code; a second one in the type of every operation would be in every handler of the service as well. And `receive` catching the `CallProblem`: the clause of `at` that raises it runs outside `receive`, so `receive` cannot see it without `at` inside the code of the service, `Orders.receive(request, fn(call) Stock.at(url) { taking_orders(call) })`, which is the shape that the review found hard.
- **How `at` and `receive` find the API: the function `api` of the module of the effect**, which `asterion api describe` already reads (`[PRG-25]`). Only a function written `fn api() -> Api` (or `-> remote.Api`) without parameters counts, read from the text; with none, the short forms are not written, and a use of one says "`deriving (Remote)` writes `Stock.at` only next to a function `api() -> Api`, which says where the service answers; declare it in the module of `Stock`". They are not required: 33 cases in the tests of the compiler derive an effect without `api`, and an API may have its `api` elsewhere, which the long form serves.
- **`receive` takes the handler as a value.** `Orders.receive(request, taking.taking_orders)` type-checks with the generic handler function `taking_orders[T, E]`, as `remote.exchange` takes `Notes.through`: inside `receive`, the result of the body is always `Answer`, so one instance of the handler is enough, and no special form is needed. A handler that is around the whole server, because it keeps state, as the shelf of the stock service, is given as `fn(call) call()`. For an API with a stream, `receive` calls `answer_in_parts`, so the line of the notes service did not change when it got one.
- **A time limit.** `at` sends with `remote.send_within(api, address, limit, call)`, which is `send` under `async.timeout`, with `remote.waiting_time()`, 30 seconds, as a page waits. A timeout gives `Unreachable` with the same text as on a page. Another limit is the long form with `send_within`, not a second argument or a second function: no example needs it, and the long form is one line. So `at` needs `Async`, which every program that serves has.
- **The page side.** The derive cannot name `ui`, which is an example, so it writes `Notes.exchange(body, message)` and `Notes.listen(body, message)`, which give what `remote.exchange` and `remote.listen` give, and `ui.call` and `ui.listen` take that one value. The page's own function `call`, 7 lines with a signature of `kept`, `Fail[X]`, and `Problem[X]`, is gone: each call is `ui.call(Notes.exchange(fn() Notes.add(input), Added))`, 17 characters longer than `call(...)`, but it says what it is and needs no function of the page. This is what "Where the helper lives" above left for later.
- **Names.** `at` and `receive` are the working names. `serve` is taken by the derived function and by `http.serve`, `handle` is a keyword, and `answer` is `remote.answer` and the usual name of the function of a request, as in both examples. `at` reads as a place, `Stock.at(url) { ... }`, and `receive` as the side that gets the request; `Orders.answer(request, code)` would read better than `receive` if it did not clash with the function that calls it. Each name is one constant in `derive/remote_short.rs` and one in the text that it writes. The six names are reserved for operations of an effect with `deriving (Remote)`, which no API of the repository uses.
- **503.** `remote.unavailable(api, request, problem)` gives 503 with `{"problem": "<text>"}`, so that the caller of the order service sees why: `Refused { status: 503, message: "the service cannot be reached: ..." }`.
- **The `request-id` is passed on with `remote.on_behalf_of(request)`** (`[PRG-21]`, proposed, added later). `at` is outside `receive`, so `receive` does not see the request, and the clause that sends runs outside the code of the request: neither can pass the ID on by itself without the tangled shape above. `on_behalf_of` is a handler of `Http` around `at` that puts the `request-id` of `request` on each request that is sent under it, 18 lines in `std/remote` and no change to the derive. With `with`, `answer` has one more line and no more nesting: `with remote.on_behalf_of(request)` before the `let`. Both services of the example write the operation and the ID of each call into their logs, as the notes service does, so one order is found in both. `remote.unavailable` takes the `api` and the `request` as well, so that its 503 has the `api-version` and `request-id` of every other answer.

What it costs: four more functions in the surface of every API package with `api` (`[PKG-14]`), the names `http` and `async` fixed in the written code as `remote` was, four more reserved names for operations, about 160 lines in `derive/remote_short.rs` and 27 in `paths.rs`, and `ui.call` and `ui.listen` changed their arguments.

## Flows (proposed, added after review)
A page cut one story into several arms of `update`, tied together only by the names of messages: `Add` sent the call, `Added(Ok(_))` emptied the form and loaded the list, and `Listed(_, Ok(notes))` showed it. `ui/flow` of `examples/ui` lets a page write the story as code that waits, and `examples/notes_flow` is the notes page written so, next to `examples/notes_web`, to be compared file by file. Nothing of the language changed.

```ml
pub fn update(model: Model, msg: Msg) -> (Model, Cmd[Model, Msg]) {
  match msg {
    Add if model.is_adding => only(model)
    Add => match checked(model.draft) {
      Ok(input) => {
        let sending = { model with is_adding: true, draft_errors: no_errors() }
        (sending, flow.run { adding(input) })
      }
      Err(errors) => only({ model with draft_errors: errors })
    }
    _ => change(model, msg)
  }
}

fn adding(input: NoteInput) -> Unit does Flow[Model] {
  let added = {
    defer flow.change(fn(model) { model with is_adding: false })
    ask(fn() Notes.add(input))
  }
  match added {
    Ok(_) => {
      flow.change(fn(model) { model with draft: Draft { title: "", text: "" }, draft_errors: no_errors() })
      listing()
    }
    Err(problem) => flow.change(fn(model) { model with draft_errors: errors_of(problem) })
  }
}
```

- **A flow is a value.** `update` stays pure and gives back a `Cmd[Model, Msg]` of `ui/flow`: `Plain` with a command of `ui`, or `Run` with the body of a flow, a function with the effect `Flow[Model]`. The runner (`flow.run_page`) starts each flow in a task of its own. `ui.Cmd[Msg]` could not hold it: the body changes the model, so its type names `Model`, and adding a parameter to `ui.Cmd` would change every page. A body holds a closure, so a test does not compare flows with `==`; it runs them (below).
- **How the flow waits.** A clause cannot keep `resume` to call it when the answer comes: `[EFF-14]` says that it is not a value and SHALL NOT be used in a closure, and the compiler says so. But a clause may wait before it calls `resume`, because its own operations go to the handlers further out (`[EFF-12]`). So the clause of `Flow.send` in the runner sends the request, waits for the response in the task of the flow, and resumes with it. Running the body again from the start with the answers so far, as `exchange` does with one call, was the other way; it is used only by tests, because in a page it would apply every change of the model again.
- **How a flow changes the model.** The model belongs to the loop of the runner, and other messages change it while a flow waits. So a flow never sets a model: `flow.change(fn(model) ...)` gives a function that the loop applies to the model as it is at that moment, and `flow.now()` reads it. Both are made of one operation, `Flow.decide(fn(model) (changed, learned))`, which changes the model and tells the flow something in the same step, so that no message comes between reading and changing; the list uses it to drop an answer for an older query and to learn whether the stats come next. Computing the new model from the `model` that `update` had when the flow started was run and lost: a search typed while the note was on its way was undone when the form was emptied.
- **Failures on the line.** A call is `flow.call(Notes.exchange(body, message))`: the same request as `ui.call` sends, and the same `Result[T, Problem[X]]`, on the line of the call. The page has a function `ask` of three lines that gives `fn(result) result` as the message. Putting the whole flow under `Notes.through`, so that a `CallProblem` ends it, was run and lost: the problem then reaches the end of the flow, and a list that cannot be loaded after a note was added showed its problem below the form of the new note. `defer` works in a flow: it switches `is_adding` off in every case, also when the flow is stopped.
- **Overlap.** Flows run side by side by default, as commands do. `flow.latest(key) { ... }` stops the flow with the same key that still runs: it ends at its wait, the request is cancelled, its `defer`s run, and the loop drops what it changes from then on. Every load of the notes list is `latest("list")`. A second click on Add is an arm, `Add if model.is_adding => only(model)`, because `update` sets `is_adding` before the flow starts; a key that ignores the new flow while the old one runs would say the same thing in a second place. In headless Chrome, two clicks on Add in one task made two notes without the arm, and so does `notes_web` today; with it, one. A list that was held on its way while another search was typed was cancelled by the page; without the key it came, and the comparison of the query dropped it, as in `notes_web`. The comparison stays, because a list that a flow of Add loads is not under the key.
- **Tests.** `flow.answered(model, cmd, answers)` runs a flow from `model` with responses made by hand, until it waits for one more, and gives the model there and the request that it waits for: so a test sees `is_adding` between the click and the answer, and compares the call as before with `remote.call_of`. It runs the flow again from the start each time, which is safe because a flow is a value and a test gives the same answers. `answered_while` changes the model before the last answer, as a message would. `flow.play` runs flows to their end against a pretend service, as `ui.play` does. The tests of `notes_web` are ported case by case; a message such as `Added(Ok(created))` is no longer a value that a test can see.
- **Where flows are not used.** A change of the model without a call stays an arm: typing, `Edit`, `AskDelete`, and what the stream of changes brings. Pausing before the stream is opened again stays `ui.after` and the message `Listen`.

The library is `examples/ui/src/flow.ast`, about 370 lines with the runner, and `lib.ast` gives seven of its functions and one type to the package with `pub(pkg)`. The page has 15 messages instead of 20 (`Listed`, `Counted`, `Added`, `Saved`, and `Deleted` are gone), `update` and `change` have 64 lines instead of 106, and `app.ast` has 437 instead of 394, because the five flows and their types are written out. What is left: a flow has no time limit of its own (`ui.within`), the type of a call that declares no failure has to be written where the type of its message does not say it, as `Problem[Never]` for the stats, and the runner is not tested without a browser, because it needs `IO`; only its part that runs one flow is.

## Reconsider if
- An API needs other names for its calls than those of its operations: it then writes the declarations of `[PRG-20]` by hand, and if that becomes common, `deriving (Remote)` needs a way to name them.
- A program that is not a page needs to call another service in many places: `through` around all of its code may then be too coarse, and a failure on the way should be at the place of each call, as `RMT-02` wanted.
- A service needs a call to another service that goes on after one call failed, inside one request: `at` ends the code under it at the first `CallProblem`, so such a service writes a `try Stock.at(...)` around each part that may fail alone.
