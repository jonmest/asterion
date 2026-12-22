# Plan

Asterion is a functional language for writing applications that are correct and safe, with code that is easy to understand. It is not a research language. A person who writes a program in it thinks about the subject of the program, not about plumbing.

So the language comes with what applications need:
- a web framework in Asterion whose use is obvious: pages, services, and typed calls between them;
- libraries in the standard library for what most software is built on, such as PostgreSQL, Kafka, DynamoDB, and gRPC;
- tools that work from the first minute: one command to start a project, clear messages, and support in editors.

Whether this is reached is found out with programs, not with more rules.

## Done
| Part | What works |
|---|---|
| The language | Types, records, `match`, traits, effects and handlers, tasks, `local`, text with `${...}`, loops, arrays, `Map`, `Set`, and numbers of every size (`spec/`) |
| JavaScript | Pages for the browser, and nothing else ([decision 0042](decisions/0042-javascript-is-for-the-browser.md)). A page contains only the parts of the runtime that it uses (`[PKG-23]`) |
| Machine code | Services and commands: one executable for x86-64 or arm64 Linux, which needs nothing else installed ([decision 0027](decisions/0027-the-native-target.md)), and images for containers. What works in a page works there with the same results |
| What programs need | Arguments, options with help, exit codes, input, files, time, dates and time zones, random numbers, connections, an HTTP client and a web server with TLS and HTTP/2, logs, measurements, and traces |
| Data | JSON, TOML, YAML, CSV, regular expressions, exact decimal numbers, compression, cryptography, and settings from files, the environment, and the command line |
| Accounts | Signing in at providers with OpenID Connect, sessions, and tokens for and from other services ([decision 0053](decisions/0053-accounts-at-providers-and-sessions.md)) |
| Other services | PostgreSQL, SQLite, Redis, Kafka, DynamoDB, and object storage, with functions for trying again, limits, and caches |
| Calls between programs | A page and its service share an effect as their API ([decision 0026](decisions/0026-an-api-is-an-effect.md)), with values over time and a check of its versions. Programs in other languages call and are called with gRPC ([decision 0054](decisions/0054-protocol-buffers-and-grpc.md)) |
| Pages | Components that keep their own state and load their own data ([decision 0028](decisions/0028-components.md)), forms and keys, states in the address and in the browser ([decision 0062](decisions/0062-pages-in-the-library.md)), and a page with its service as one project |
| Packages | Dependencies by path and from Git with versions and a lock file, publishing, workspaces, trust, and a comparison of public declarations |
| Tools | `asterion new`, `check`, `dev`, `test` with coverage, `--watch`, `doc`, `fmt`, `audit`, `publish`, a language server, and the files of a release |

`effects.md` says which effects there are, and what is missing.

## Next
The order is the order of the table. Parts that do not touch each other are built at the same time.

| Part | Result |
|---|---|
| 1. HTTP | Routes with typed parts, bodies read into records, files from forms, WebSockets, and a client that is as short to use |
| 2. Looking into running programs | A profile, the list of tasks, and memory, of a program that runs |
| 3. More services | Redis and SQLite, with one effect for both SQL databases |
| 4. Other programs | Starting them, with their input and output |
| 5. gRPC | Protocol Buffers and calls to and from services in other languages |
| 6. The first release | A license, files to install without Rust, and a guide that was tried by people who did not write the language |

Speed is good enough for now, and the parts above come first. A program that got much slower, or needs far more time than it should, is a mistake to fix. The web server keeps one runtime for all cores: one for each core would be faster for short answers, but one slow request would hold up every connection of its core.

## Then
We decide from what we learned. `later/` contains ideas that are already worked out. None of them is promised, so nothing that ordinary programs need may be only there: it has a step in this plan. The trait `Hash` is there as well, because only hash collections need it.
