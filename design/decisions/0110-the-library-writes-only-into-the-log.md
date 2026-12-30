# 0110 — The Library Writes Only Into the Log

**Date:** 2026-12-30

**Status:** Decided. The owner decided that no part of the library writes without its type saying so. How is decided here. It changes what 0076, 0077, and 0088 say about the standard error.

## Context
The type of a function says all that it does. That is the most important promise of the language, and the library broke it: Kafka, the web server, and the client of Postgres wrote lines to the standard error, and no type said so. Whoever read `HttpServer.serve(address, routes)` could not see it, could not turn it off, and could not send it anywhere else. A program with a log in JSON got lines from there that were an entry with one long text and no fields.

These were the places:

| Who wrote | What | Now |
|---|---|---|
| `HttpServer.serve` | A route failed, or its answer broke off, or could not be sent | Entries `request failed`, `answer broken off`, `answer not sent` |
| | A panic in a request, with its calls | Entry `request panicked`, or a part of the entry of `observed.logged` |
| | All places for connections are taken, or the system gives no more | Warnings |
| | A client was refused because of its certificate | Warning |
| | New keys that cannot be used | Entry with the level `Error` |
| | The program is asked to stop, and requests still run | Entry with the level `Info` |
| `grpc.serve` | The same for calls | The same |
| `tcp.serve`, `tcp.served` | A connection failed, or the system gives no more | Entries `connection failed`, and a warning |
| `kafka.connect` | What happens with servers, groups, and messages | Entries with fields, in the log of `connect` |
| | The program is asked to stop, and messages are in work | Entry with the level `Info`, for each group |
| `postgres.connect` | `sslmode=no-verify` | Warning |
| Redis, SQLite, `Http`, tasks, `asterion dev` | Nothing | Nothing. `asterion dev` is a tool and no part of a program |
| The program itself | `Console`, `echo` | Stays |
| The end of a program | A panic, a failure of `main`, an output that cannot be written | Stays |
| The standard error itself | How many texts were lost, because nobody read them | Stays |
| A person with `SIGQUIT` | What every task does | Stays |

## Choice
**What the library has to say is an entry of `Log`,** so these five functions have `Log` in their type, and `main` says once where the log goes. The rest of a program is as it was: a service with a web server, Postgres, and Kafka has one line for all of them, and most had it already.

**A small server has two lines more:** an import and `with log.to_standard_error`. We looked for a way without them, such as a function `serve_quietly`, or a parameter `log: Nowhere`. The word would have to be there in every small server and is not shorter than the line, and a server that says nothing when a route fails is what nobody wants while they try something. Whoever leaves the line out gets a message that has it, ready to copy. A server without a log says `with log.ignored`, which is the same word as in a test.

**A server says that it `listens`.** That was `observed.servers_logged`. With `Log` in `serve`, it is one function less to know, and the line `print_line("the service is at ..")` in each `main` is not needed either. It came before the server listened, and stayed there if it could not.

**A task of its own writes,** and requests, connections, and messages never wait for the log. What they say goes into a queue of the runtime library with up to 1,000 entries and 4 MB. When it is full, new entries are left out, and one entry says how many. The first ones say how it began, which is what a person looks for.

**Nothing is lost at the end.** `serve` and `connect` end when all that was said is written, also if they fail or are cancelled. What comes while the block of `connect` ends, such as messages that were not kept, is part of that. A handler that never returns keeps the program from ending, as every `defer` does, and a second Ctrl-C ends it.

**A handler of `Log` cannot call itself.** A clause runs outside of its `handle`, so what it says goes to the log around it. A handler that sends entries with Kafka stands inside of `kafka.connect`, whose own entries go to the log around that. So the language gives this, and nothing has to look for circles.

**A handler of `Log` that fails ends the program with a panic,** which names the entry. A failure of `serve` would be nicer, but the last entries are written in a `defer`, and code there cannot fail outward. Going on without a log would hide that it is gone.

**One failure is one entry.** `observed.logged` has more to say of a request than the server: its number, its trace, how long it took. So it takes the cause out of the answer that it gives back, and the panic out of the request, and the server only says what is still there. Before, a panic gave two entries, `request stopped` and the panic. An answer from status 500 on whose cause nobody wrote, because the service had no `observed.logged`, was silent, and is an entry now.

**Entries have the same message each time,** and what differs is in fields. `to_standard_error` counts what comes too often by its message, and a person searches for it.

**A panic that ends the program stays on the standard error,** also one in a handler that all requests use: the log can be what is broken.

**`kafka.collected` has `Log` too,** though it is for tests. Whether a message was set aside, and why, is something that a test looks at. The others write `with log.ignored`.

**`postgres.connect` has `Log` for one warning.** An address comes from the settings of a machine, and not from whoever wrote the program, so somebody has to hear that nobody checks the server. A failure of `connect` would be too much: managed databases without a proper certificate need it.

## What we did not choose
- **An effect of its own for notices.** Each program would handle two that mean the same.
- **`consume` with `Log` in its type,** instead of `Kafka.say`. Then the task that handles a message waits for the log.
- **Writing in the task of the request.** With a slow log, tasks of requests that have their answer already would pile up, because the client sends the next one.
- **The place of a server in every entry about a request.** Two servers in one program have other paths.

## Costs
- **Speed:** A server that answers `hello` gives about 165,000 answers in a second on 32 connections, before and after. What differs is smaller than what differs between two runs.
- **Size:** A program that prints `hello` is 49 KB larger (4.39 MB), because every start program can keep notices, and one with a small web server 197 KB (4.96 MB), most of which is `to_standard_error`, which most services had already.
- A program that handles `HttpServer`, `Tcp`, `Kafka`, or `KafkaClient` itself has other operations to pass on. Nobody has one yet.
- Each server and each connection to Kafka is one task more, which `Inspect.tasks()` shows as one that waits for something to write into the log.
