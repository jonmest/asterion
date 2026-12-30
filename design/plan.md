# Plan

Asterion is a functional language for writing applications that are correct and safe, with code that is easy to understand. It is not a research language. A person who writes a program in it thinks about the subject of the program, not about plumbing.

So the language comes with what applications need:
- a web framework in Asterion whose use is obvious: pages, services, and typed calls between them;
- libraries in the standard library for what most software is built on, such as PostgreSQL, Kafka, object storage, and gRPC;
- tools that work from the first minute: one command to start a project, clear messages, and support in editors.

Whether this is reached is found out with programs, not with more rules.

## Done
| Part | What works |
|---|---|
| The language | Types, records, `match`, traits, effects and handlers, tasks, `local`, text with `${...}`, loops, arrays, `Map`, `Set`, ranges, and numbers of every size (`spec/`). `main` leaves out its effects, and `echo` shows a value without one |
| JavaScript | Pages for the browser, and nothing else ([decision 0042](decisions/0042-javascript-is-for-the-browser.md)). A page contains only the parts of the runtime that it uses (`[PKG-23]`) |
| Machine code | Services and commands: one executable for x86-64 or arm64 Linux, which needs nothing else installed ([decision 0027](decisions/0027-the-native-target.md)), and images for containers. What works in a page works there with the same results |
| What programs need | Arguments, options with help, settings, exit codes, the terminal, files, other programs, time, dates and time zones, random numbers, JSON, TOML, YAML, CSV, regular expressions, exact decimal numbers, compression, and cryptography. Each effect has a handler for tests that needs nothing outside |
| The library | One form over all of it ([decision 0074](decisions/0074-what-the-library-stands-on.md)): the same word means the same everywhere, each type has a module of its own, options are parameters with default values, and a call that can fail gives a `Result`. It is tried with public test suites of others |
| Formats of others | A field can have another name outside, and a choice without values is plain text ([decision 0063](decisions/0063-names-for-the-outside.md)), so the API of somebody else needs no code by hand |
| Networks | A web server and a client with typed routes, bodies in parts, forms with files, WebSockets, TLS, and HTTP/2, and connections without HTTP |
| Accounts | Passwords, signing in at providers with OpenID Connect, sessions, and tokens for and from other services ([decision 0091](decisions/0091-sessions-and-accounts-in-the-library.md)) |
| Other services | PostgreSQL and SQLite with one effect, Redis, Kafka, and object storage, and DynamoDB in a package, with functions for trying again, limits, and caches |
| Calls between programs | A page and its service share an effect as their API ([decision 0026](decisions/0026-an-api-is-an-effect.md)), with values over time and a check of its versions. Programs in other languages call and are called with gRPC ([decision 0054](decisions/0054-protocol-buffers-and-grpc.md)) |
| Pages | A part of `std`: components that keep their own state and load their own data ([decision 0028](decisions/0028-components.md)), forms and keys, states in the address and in the browser ([decision 0062](decisions/0062-pages-in-the-library.md)), and a page with its service as one project |
| Services that stay up | A panic in one request gives status 500, and the server goes on ([decision 0068](decisions/0068-a-panic-in-a-request.md)). A service that is asked to stop finishes the requests that still run. Values in HTML are escaped, as those in SQL are apart from it |
| Running programs | Logs, measurements, traces, profiles, the list of tasks with what each waits for, and a debugger |
| Packages | Dependencies by path and from Git with versions and a lock file, the version of Asterion that a package is for, publishing, workspaces, what each package may do in a program, and a comparison of public declarations |
| Tools | `asterion new`, `check`, `test` with coverage, `--watch`, `doc`, `fmt`, `audit`, `publish`, and `dev`, which builds a page, a service, or a command again after a change and starts it again |
| Editors | A language server for all packages of a workspace, which writes the change that a message describes and the imports that are missing, and an extension for VS Code |
| Speed | Arrays and maps that nobody else has are changed in place. Of the library, only what a program reaches is compiled ([decision 0093](decisions/0093-only-what-a-program-reaches.md)) |
| A release | Files to install without Rust, for x86-64 and arm64 Linux ([decision 0040](decisions/0040-releases.md)). It was tried in full on one machine, and nothing is published yet |
| Documents | A guide, one for services, and a page about common mistakes. The tests of the repository compile and run their code |

`effects.md` says which effects there are, and what is missing.

## Next
Release 0.1 comes when looking for faults finds nothing any more that matters.

| Part | Result |
|---|---|
| Rounds of looking for faults | Programs that use the whole library together, on real servers, under load, and with wrong and hostile input. What they find is repaired, and a round that finds nothing that matters is the last one |
| Release 0.1 | A tag on GitHub, which builds and tries the files on both kinds of machine, and a person who reads the draft and publishes it |

## Then
We decide from what we learned from people who use it. `later/` contains ideas that are already worked out. None of them is promised, so nothing that ordinary programs need may be only there: it has a step in this plan.

The web server keeps one runtime for all cores: one for each core would be faster for short answers, but one slow request would hold up every connection of its core.
