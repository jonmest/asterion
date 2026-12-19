# Plan

Asterion is a functional language for writing applications that are correct and safe, with code that is easy to understand. It is not a research language. A person who writes a program in it thinks about the subject of the program, not about plumbing.

So the language comes with what applications need:
- a web framework in Asterion whose use is obvious: pages, services, and typed calls between them;
- libraries in the standard library for what most software is built on, such as PostgreSQL, Kafka, and DynamoDB;
- tools that work from the first minute: one command to start a project, clear messages, and support in editors.

Whether this is reached is found out with programs, not with more rules.

## Done
1. Core and JavaScript, and `asterion test`. The first tests run.
2. Records, `match`, closures, and patterns for lists. Programs with their own types run.
3. Basic effects, and `asterion run` with `Console`. The idea that makes Asterion different can be tried.

`effects.md` says which effects there are, and what is missing.

## Next
Each step ends with something to try.

| Step | Result |
|---|---|
| 4. Loops, arrays, text with `${...}`, traits | Programs of a few hundred lines |
| 5. What every program needs: packages, arguments, input, files, time, random numbers | Programs in several packages that read and write something |
| 6. The cart page of `examples/shop_frontend`, without a server | It runs in the browser. We learn what is annoying, and change it |
| 7. Waiting, tasks, and the network | A program that asks several servers at once, with a time limit |

Step 4 has these parts, in this order:

| Part | What works afterwards | Status |
|---|---|---|
| 1. Traits | `trait`, `impl`, `[T: Show]`, functions with a body in a trait, `trait Ord: Eq`, `type Item`, and `I.Item` in the fields of types | done. `deriving` cannot ask for a trait of `I.Item`, so such a field needs a bound that fixes the type, or an implementation by hand |
| 2. Standard traits | `==`, `<`, and `+` on all types that implement them, `==` for text, and `deriving (Eq, Ord, Debug)` | done |
| 3. Text | `"${order}"`, ordering text, functions such as `i32.parse`, and every failure with `Display` can leave `main` | done |
| 4. Variables and loops | `let mut`, assignments, `while`, `while let`, `break`, `continue`, `return`, and `let` outside of functions | done |
| 5. Arrays | `[1, 2]`, `items[i]`, `items[i] = x`, `map`, `filter` | done. `items[i] = x`, `push`, `set`, `concat`, and `take` change an array in place when only the variable can reach it ([decision 0022](decisions/0022-arrays-changed-in-place.md)). Also when clauses of a handler or closures change the variable, for an array in a field of the record in such a variable, and for an array in a field of a record that is an element of such an array, as a stack of open elements. An array deeper than that, or in a variant, still copies, and a change of it in a loop or a clause gets a warning with the reason (`[EXP-07]`) |
| 6. `for` | Ranges, arrays, lists, and all types with `Iter` | done |
| 7. `Map` and `Set` | Both, written in Asterion | done |
| 8. Floating-point numbers and `Char` | `1.5`, `'a'`, and their functions | done |
| 9. `deriving` for every trait on opaque types | `opaque type Id = i32 deriving (Show)` | done |
| 10. Templates with a tag | `sql"select ${id}"` | done |
| 11. `local` and `kept` | The compiler checks what may be kept. Closures can then use `mut` variables from outside | done. A function type inside of another type, as in `List[fn(local Tx) -> i32]`, fits only where the same parameters are `local`. The functions of the library that only read a value take it as `local`. So do the functions of `Eq`, `Ord`, `Display`, and `Debug`, and an implementation that writes no mode has the one of the trait. The other traits, such as `Iter.start`, do not, so `for` over a `local` value of a type that is not one of the library's collections is refused |

Step 5 has these parts. All of them are done.

| Part | What works afterwards |
|---|---|
| 1. Packages | `asterion.toml` with a name and dependencies by path. Only what is `pub` can be used from another package |
| 2. `Env` and input | Arguments, environment variables, and reading lines |
| 3. `Files` | Reading and writing text files |
| 4. `Clock` and `Random` | The current time, and random numbers |

Layers, versions, and downloading packages build on this, and stay in `later/packages.md`.

Functions inside of functions are not part of a step. They have no rule yet, and closures do most of their work.

Step 6 needs three more things:

| Part | What works afterwards |
|---|---|
| Calling JavaScript (done, except for some types) | Asterion code can use functions of the browser (`spec/07-ffi.md`). A result can be a number, `Bool`, `Char`, text, an array, a tuple, a record, an `Option`, a `Result` or another type with variants, a type that contains itself, or a function. JavaScript can call a function that it got with such values too, also inside of a record. A function that JavaScript calls cannot have effects yet, and `T.Item` cannot cross to JavaScript yet |
| Output for the browser (done) | `asterion build` writes a program that a page can load, and a page for it if the package has none. `asterion dev` serves it, and builds and loads it again after each change. A program gets only the parts of the runtime that it uses (`PKG-23`), so a page with a button is about 83 kB instead of 171 kB |
| A small `ui` library (the package `examples/ui`, which `examples/counter`, `examples/cart`, and `examples/notes_components` depend on) | Pure `update` and `view` functions, which show a page and react to clicks and typing. `update` can also ask for a message after some time, or for a request with `Http` whose answer comes back as a message. The loop waits for the next click, typing, or answer with a foreign function that returns a promise (`spec/07-ffi.md`, `FFI-12`). A view can also emit its page through the effect `Page`, or speak intent through `Ui`, instead of returning a tree ([decision 0023](decisions/0023-pages-as-effects.md)); the components of `examples/notes_components` do; `examples/names_page` is the program of part 8 of the guide |

`examples/cart` is a first version: the cart is in memory, and paying gives a pretend answer after a short time. It does not use the types of `shop_api` yet. `Decimal` and JSON, which they need, are in the library now. Remote calls are not part of this step; they are part 7 of step 7.

Step 7 has these parts, in this order:

| Part | What works afterwards | Status |
|---|---|---|
| 1. Waiting | `Async.sleep`, `Duration`, and handlers of every effect that wait | done |
| 2. Tasks | `async.scope`, `spawn`, `wait`, cancelling, `async.timeout`, and `async.simulate` for tests | done. A task is cancelled only at an operation of `Async` |
| 3. `Http` | Requests to web servers on what the platform has | done. The body of a request can be sent in parts on Node (`PRG-19`) |
| 4. Files that do not stop other tasks | Reading and writing a file lets other tasks run | done. The waiting handler is used when `main` names `Async` and the effect |
| 5. `Net` and servers | Connections, and programs that answer requests: `examples/echo_server` and `examples/web_server`. Bodies in parts, for uploads, files, and events over time (`PRG-19`) | done, on Node. No encryption |
| 6. Channels | Tasks that send each other messages: `s.channel(capacity)`, `send`, `receive`, and `close` (`EFF-23`), and a panic that lists what each task waits for when none can go on (`EFF-43`). `examples/account_actor` uses them | done. They need no `once`: a value that is sent cannot change, and an array that was changed in place is copied at its next change. A reply that cannot be forgotten (`EFF-42`) still needs `once`, so a question carries a channel for its answer. `for` cannot read a channel, and nothing waits on several channels at once |
| 7. Calls between programs | A page and its service share an effect with `deriving (Remote)` as their API, and `std/remote` carries its calls over HTTP with JSON (`PRG-20` to `PRG-23`, [decision 0026](decisions/0026-an-api-is-an-effect.md)). `examples/notes_api`, `examples/notes_components`, and `examples/notes_shared` use it | done. `deriving (Remote)` on the effect writes the operations as data and the handler of calls; the path and the version are one function written by hand |
| 8. Values over time | An operation of an API can give a `Stream[T]`, which the service sends as `text/event-stream` and the caller reads with `remote.next` (`PRG-24`). Publishers hand a change to every subscriber and drop one that is full (`EFF-48`), and `try_send` sends without waiting (`EFF-23`). A page keeps streams open as `Sub` values of `examples/ui`, and the notes page shows the notes that another page adds, changes, or deletes ([decision 0026](decisions/0026-an-api-is-an-effect.md)) | done, on Node and in the browser. A page reads a stream one byte at a time, and the browser allows six connections to one address over HTTP/1.1, so a page should keep one stream open |
| 9. The version of an API | `asterion api describe` writes what another program sees of an API, `asterion api check` compares it with `api.lock` and says which changes an older caller cannot use without a new version, and `asterion api accept` writes it (`PRG-25` to `PRG-27`, [decision 0026](decisions/0026-an-api-is-an-effect.md)). `examples/notes_shared` and `examples/shop_api` have an `api.lock` | done. What a function that checks a type accepts is only a notice, also for a type that gets a check |
| 10. Forms with several fields | A form checks each field with the function of the shared package that the service checks with, shows each reason beside its field, and sends nothing while one is wrong. A value that the service refuses comes back with its place as data: `DecodeError` has `at` and `by_check` (`TYP-56`), the answer 400 has `invalid`, and the caller gets `Invalid { at, reason }` (`PRG-20`, `PRG-21`). `Problem.Refused` became `Failed` ([decision 0026](decisions/0026-an-api-is-an-effect.md)). The notes page and the cart do it | done. A call with several wrong values is refused with the first one only, because decoding stops there |
| 11. Care for calls | An operation that only reads is named in `deriving (Remote(list, stats))` and sent with `GET`, which the service refuses for every other operation (`PRG-21`); `api describe` shows it as `read`, and `api check` knows which caller marking or unmarking one breaks (`PRG-25`, `PRG-26`). A command of a page waits at most 30 seconds, `ui.within` changes it, and a page sends a `request-id` that the answer and the log of the service show (`PRG-23`). No call is sent again by itself. A test drives the notes page in headless Chrome, and says when it could not run ([decision 0026](decisions/0026-an-api-is-an-effect.md)) | done. A stream has no time limit and its answer does not repeat the `request-id`; a service logs its calls in its own route, because an effect that every service would have to handle is not free |
| 12. A service that calls another service | Next to `fn api() -> Api`, `deriving (Remote)` writes one phrase for each side: `Stock.at(address) { ... }` for a caller, with a time limit of 30 seconds, and `Orders.receive(request, handler)` for a service, and `exchange` and `listen` for a page, which `ui.call` and `ui.listen` take (`PRG-20`, `PRG-23`). `examples/orders` calls `examples/stock`, with `at` around one request, so that a stock service that is down costs one request a 503 (`remote.unavailable`) and not the server ([decision 0026](decisions/0026-an-api-is-an-effect.md)) | done. `remote.on_behalf_of(request)` around `at` passes the `request-id` of a request on to the calls that it makes, and both services log the operation and the ID of each call (`PRG-21`, proposed). A clause of a handler has no guard (`later/guards-on-clauses.md`) |

Machine code comes after JavaScript (`decisions/0010-javascript-first.md`).

## Then
We decide from what we learned. `later/` contains ideas that are already worked out. None of them is promised, so nothing that ordinary programs need may be only there: it has a step in this plan. The trait `Hash` is there as well, because only hash collections need it.
