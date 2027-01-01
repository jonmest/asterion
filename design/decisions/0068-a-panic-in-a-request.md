# 0068 — A Panic in a Request

**Date:** 2026-12-22

**Status:** Accepted.

## Context
A panic is a bug, and it ends the program (`[MODE-26]`), because nobody knows what the program had half done. For a command that is right. For a service it meant that anybody who found one division by zero in one route could switch it off for everybody, as often as it was started again. Requests share little: each has a task of its own, values do not change, and a task cannot use a `mut` variable from outside (`[EFF-31]`).

## Choice
**A panic in the function of a route ends its request with status 500, and the server goes on** (`[PRG-100]`). It cannot be caught: no code of the program learns that other code of it panicked, and the end of a request is the only border. There is nothing to switch on or off.

### What can be half changed, and what limits it
| What | What happens to it |
|---|---|
| Values, and `mut` variables of the request | They are gone with the request. Nobody else could see them |
| `mut` variables of a handler around the server, while one of its clauses runs | They can be half changed, and every request uses them. **The program ends** |
| The same variables between two operations | Each operation was done whole. Two that belong together, such as `Stock.take` and `Orders.add`, can be half done. A program that needs both or none makes one operation of them |
| A database | A transaction that was not committed is taken back. A statement outside of a transaction stays |
| A file that the request writes | It stays as far as it was written. `files.save` puts a file in its place only when it is whole |
| What a `Lock` protects | The lock is free again. What the request did while it had the lock stays |
| Another service, or a message that was sent | It stays, as after every failure |
| An answer in parts that has begun | It is broken off, so the client sees that it is not whole |

### Deferred code runs
`[MODE-26]` leaves out pending `defer` expressions when the program ends, because nothing needs them then. When the server goes on, they are what gives back a place of `resilience.at_most`, a connection of the pool of `std/redis`, a lock in Redis, a value that a cache waits for, a temporary folder, or a number of `std/metrics`. Without them, a few requests that panic would have used up what all requests share, and the service would have stopped after all. So a request that panics is stopped as a task that is cancelled (`[EFF-36]`), which every `defer` has to expect already.

### When the program still ends
- **A clause outside of the request was running.** This is asked where the clause comes back, by looking whether it is one of the handlers that the request got from outside. Handlers of the runtime library, such as that of `Files`, do not count: they check what they get before they change anything.
- **The stack or the memory is full.** That is found where no code can go on, so the request could not let go of its connections, transactions, and memory, and a few such requests would stop the service as well. Go ends the program for a full stack, too.
- **Mistakes of the compiler or the runtime library**, for the same reason.

## How it is done
`0029` says how a panic that a test expects lets go of what the code owns: it is a stop signal that every function passes on. A program that calls `http.serve` now has the same checks, and its requests are left in the same way. Two things are different:
- **The ways out run deferred code.** The pass that adds the checks comes after the lowering and knows no `defer`, so the lowering adds the check itself where a `defer` is around a value that can panic. All checks after a `defer` go to one copy of its code. A copy for each made a function with three such expressions 28 times as long.
- **The message is written at once**, where the calls are still there to be listed, with the request before it. In a test it is given to `assert_panics` instead.

The runtime library notes on the fiber of the task what a panic ends. Tasks of scopes inside of the request take it over.

Panics of the runtime library about something that was closed, stopped, or answered before now unwind as well, so that `Files.close` twice is a 500 and not the end.

## What it costs
Only programs with `http.serve` have the checks. As the best of 96 rounds, a function that only calls itself, a loop of calculations, and changes of a `Map` with text as keys took the same time with and without them. The executable of `examples/web_server` grew from 4,096,032 to 4,128,800 bytes, and that of `examples/notes_api` from 12,144,672 to 12,238,880. A program with twelve routes, SQLite, and `std/resilience` takes 10% longer to compile.

This needed two changes of the code generator, which every program gets: checks that only let go of the same locals share that code, and the facts about numbers are no longer copied at each check.

## Small functions come to their calls all the same (31 December 2026)
The measurements above missed the largest cost. A function with a `panic` was never put in the place of a call that has a check, because only the call said that the deferred code of the caller has to run. Every `match` has a `panic` for the case that cannot be. So in a program with a server, `and_then`, `map`, and every small function with a `match` stayed calls, and made their objects. None of our benchmarks has a server, so nobody saw it. We compiled them as if they had one, and counted the instructions of their work, compared with the same program without a server:

| | Before | After |
|---|---|---|
| `basics/options` | 9.97 | 1.03 |
| `basics/failures` | 5.32 | 0.99 |
| `clean/chain` | 1.73 | 0.94 |
| `basics/text_split`, `text/base64_both` | 1.25 | 1.00 |
| `numbers/matrices` | 1.12 | 1.12 |
| The middle of twelve benchmarks | 1.12 | 1.00 |

- **A panic of such code leads to the check of the call**, as the lowering writes a panic with deferred code around it.
- **A check that only passes on needs no way to it.** What stops in the code of the call leaves the function by itself. Before, each calculation in it got a check of its own, so the function was soon too large to come to its calls.
- **A panic passes the check of a `handle`**, because no `handle` takes one. Only deferred code has to know of it.

**Leaving out the check after functions that cannot stop is not worth it.** Of the 927 direct calls in `app_registry`, 6% go to functions that can neither stop nor panic, 17% to those that can only panic, and 76% to those that can stop. In `exchange`, with 1,731 calls, it is 3%, 24%, and 73%. We left the checks out as a trial, also those after functions that only panic. In the programs that we counted before we stopped, that saved 3% of the instructions at most.

Random programs run in a request now as well (`cargo xtask random-programs --in-request`), and are compared with a build for a debugger, which does not go through the simplifier.

## Alternatives
- **Leaving the stack of the task as it is, and going on.** The runtime library does this for a panic that ends the program. Here, each panic would keep memory, files, and transactions for ever.
- **`catch` in the program**, as `recover` in Go. Then every function could go on after a bug of another one, and nobody could say any more what is half changed.
- **Ending the program after a number of panics.** A stranger decides about that number.
- **One process for each request, or a second one that starts the first again.** Every connection of the process would still be lost, and a session or a cache in memory with it.

## Reconsider if
- A service with gRPC needs the same. Its calls run in tasks of their own as well, and the border could go around them.
- The checks cost a service a part of its time that can be measured.
