# 0123 — The Code Between Two Programs Is a File

**Date:** 2026-12-31

**Status:** Decided. Rules: `[PRG-20]` to `[PRG-27]`, `[PRG-240]`, `[PRG-265]`, and `[PKG-03]`. It takes the place of what [0026](0026-an-api-is-an-effect.md) says about `deriving (Remote)`. That an API is an effect, how a call travels, and what `api.lock` is for stay as they are there.

## Context
`deriving (Remote)` after an effect wrote a type and seven functions: `NotesCall`, `Notes.through`, `serve`, `at`, `route`, `answered`, `exchange`, and `listen`. They stood nowhere. Whoever found `Notes.through` in a program and looked for it found a word in a list after the effect, and no code.

Three more things were hard to see:

- `at` ended all code below it when one call did not get through. So it had to stand around each request, and around the server it would have ended the server. Nothing in its form said so.
- An operation could fail in two ways, and only one was in its type.
- The library had a right that no package had: the compiler knew `std/net/remote` by name, and wrote code for it.

## Choice
### A command writes the code into a file
`asterion api write` writes `stock_remote.ast` beside `stock.ast`. It has two functions, `at` for the caller and `answer` for the service, in the language as everybody writes it. `[PRG-20]` shows one in full.

- **It is checked in.** It is a contract between two programs, and a review shows what changes in it. The names on the way are texts in the file.
- **It is made from the code of the effect alone,** without types. So the command works right after a change of the effect, when nothing compiles.
- **An old file is an error, and not a warning.** We renamed the parameter `count` to `number` and gave it another type, and the old file compiled without a word. Both programs would have run, and not understood each other. The error names the first difference and the command.
- **A package that came from elsewhere is not compared.** Nobody here could repair it, and another version of `asterion` may have made it.

### Every operation says that a call can fail
`fn left(item: String) -> u32 does Fail[CallProblem]`, also for a handler in the same program. So a failure belongs to one call, `at` stands once in `main`, around the server too, and moving a service to another program changes one line. What the service says is the result, a `Result` if it can say no. The cost is a `?` at each call, also in a program where nothing can go wrong on the way, and `resume(Ok(taken))` in a handler, where `taken` is a `Result` itself.

### Nothing that a package cannot do
`std/net/remote` is an ordinary module: what the file calls are functions, and the compiler knows none of them. A test copies it into a package and runs the same programs with it, calls and feeds. That needed six things of the library that only the library could use before. They are for everybody now:

| Now public | What it is for |
|---|---|
| `error.reason()` of an `HttpError` | What went wrong without the address, for a person |
| `request.is_from_another_site()` | The check that protects a service whose callers have cookies |
| `request.request_id()` | The number of a request, checked so that a log can show it |
| `urls.without_password(text)` | An address for a log |
| `events.from_body(body)` | The events in any answer, and not only in one to a `Get` |
| `Route.at(path, answer)` | A route for every method, for an API beside other routes |

What still knows an API by its form is the command, as `asterion proto` knows a `.proto` file, and the check for old files.

### An effect of one target in a package for both
`answer` of an API with a feed has `HttpStream`, which only native programs have, and the package is for the page as well. `[PKG-03]` forbade a module for both to name such an effect, with an exception for what `deriving (Remote)` wrote. Now every module for both may name one: the type of a function says that it needs it, so whoever calls has it or handles it, as with every effect. A module that only one target has still cannot be imported.

The mistake is found further away than before: not where a package names the effect, but where the `main` of a page needs it. So the message there names the call, the effect, and the target.

### What is gone
`deriving (Remote)`, the module `std/net/remote/calling`, the effect `Caller`, the type `Problem[X]`, and `ask` of `std/web/page`. After an effect, `deriving` is an error that names the command. What the library had in their place:

- **Who calls** is in the request. A function around `answer` looks at it and gives the handler what it found (`[PRG-22]`).
- **A call of a page** is a call like any other, with `with notes_api.at(remote.here)` before it. A `load` runs its block to learn the request, which its documentation says first.
- **The types of an effect** are checked at the effect, and not in the made file: `let api: Api` beside it says that they are sent.
- **Values from outside** were known to the compiler by the code that it wrote. Now the warnings follow every value through the operations of an effect, from the call into the handler and with `resume` back. So they find more than before, also for effects that have nothing to do with an API.

## What a reader could miss
- **The code of a page repeats `with notes_api.at(remote.here)`** in each event and each load that calls the service. A page has no `main` around its events that could say it once.
- **The effect and `api` have a file of their own,** and cannot stand in `lib.ast`: what is made imports the effect, and the index passes on what is made. The command says so, with the name of the file.
- **Of several wrong arguments, the answer names the first.** They are read one after the other now. Inside of one argument, such as a form, it still names all.
- **A `GET` of an operation that does not exist gets 405 and not 404,** because the library knows only the reads. The text names them.
- **A parameter that an older service does not know** was called harmless. It takes no notice of it, and nobody hears of that: with `discount`, the price is wrong. `asterion api write` and `check` say now to update the service first.

## What we did not choose
- **Parameters of `answer` for other sites that may call.** Hardly any service needs them, and they would stand in every file. `remote.allowing(request, origins: [..])` goes around the request where a service wants it. Without it, or with an empty list, nobody is allowed.
- **A type for both kinds of failure,** as pages had with `Problem[X]`. It put a wrapper into every `match` and every handler.
- **Calls that wait for each other and go together.** Fifty calls together are still fifty queries in the service. An operation that takes a list is one, and everybody sees it.
- **The names of operations checked in `reads: ["left"]` by the compiler.** It is a text that has to fit a name. The command and the check for old files compare it, and anything else would be new syntax for one library.
