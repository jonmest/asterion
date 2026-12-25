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
| Networks | A web server and a client with typed routes, bodies in parts, forms with files, WebSockets, TLS, and HTTP/2, and connections without HTTP |
| Accounts | Passwords, signing in at providers with OpenID Connect, sessions, and tokens for and from other services ([decision 0091](decisions/0091-sessions-and-accounts-in-the-library.md)) |
| Other services | PostgreSQL and SQLite with one effect, Redis, Kafka, and object storage, and DynamoDB in a package, with functions for trying again, limits, and caches |
| Calls between programs | A page and its service share an effect as their API ([decision 0026](decisions/0026-an-api-is-an-effect.md)), with values over time and a check of its versions. Programs in other languages call and are called with gRPC ([decision 0054](decisions/0054-protocol-buffers-and-grpc.md)) |
| Pages | Components that keep their own state and load their own data ([decision 0028](decisions/0028-components.md)), forms and keys, states in the address and in the browser ([decision 0062](decisions/0062-pages-in-the-library.md)), and a page with its service as one project |
| Running programs | Logs, measurements, traces, profiles, the list of tasks with what each waits for, and a debugger |
| Packages | Dependencies by path and from Git with versions and a lock file, the version of Asterion that a package is for, publishing, workspaces, trust, and a comparison of public declarations |
| Tools | `asterion new`, `check`, `dev`, `test` with coverage, `--watch`, `doc`, `fmt`, `audit`, `publish`, a language server, and the files of a release |
| Documents | A guide, one for services, and a page about common mistakes. The tests of the repository compile and run their code |

`effects.md` says which effects there are, and what is missing.

## Next
People who had never used the language wrote programs with it. What follows comes from what stopped them. Parts that do not touch each other are built at the same time, and the release comes last.

| Part | Result |
|---|---|
| Pages in the library | The library for pages becomes a part of `std`, with forms, keys, and fields for more than text. A page then needs no package from this repository |
| JSON as others write it | A field can have another name outside, and a choice without values is plain text, `"Red"`. So the API of somebody else needs no code by hand |
| Services that stay up | A panic in one request gives status 500, and the server goes on. A service that is asked to stop finishes the requests that still run. Text in HTML is escaped, as values in SQL are apart from it already |
| The editor | Right also with several packages. It offers the change that a message describes, and names that are not imported yet |
| `asterion dev` for every program | It builds a service or a command again after a change and starts it again, and a page keeps its state when only its style changes |
| Speed | Maps that are changed in place, as arrays are. Builds that do nothing twice |
| One form over the whole library | The same word means the same everywhere, each type has a module of its own, and options are parameters with default values. This breaks programs once, so it is the last change before the release |
| Release 0.1 | Files to install without Rust |

## Then
We decide from what we learned. `later/` contains ideas that are already worked out. None of them is promised, so nothing that ordinary programs need may be only there: it has a step in this plan.

The web server keeps one runtime for all cores: one for each core would be faster for short answers, but one slow request would hold up every connection of its core.
