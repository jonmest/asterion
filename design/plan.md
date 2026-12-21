# Plan

Asterion is a functional language for writing applications that are correct and safe, with code that is easy to understand. It is not a research language. A person who writes a program in it thinks about the subject of the program, not about plumbing.

So the language comes with what applications need:
- a web framework in Asterion whose use is obvious: pages, services, and typed calls between them;
- libraries in the standard library for what most software is built on, such as PostgreSQL, Kafka, and DynamoDB;
- tools that work from the first minute: one command to start a project, clear messages, and support in editors.

Whether this is reached is found out with programs, not with more rules.

## Done
| Part | What works |
|---|---|
| The language | Types, records, `match`, traits, effects and handlers, tasks, `local`, text with `${...}`, loops, arrays, `Map`, `Set`, and numbers of every size (`spec/`) |
| JavaScript | Programs for Node and pages for the browser. A program contains only the parts of the runtime that it uses (`[PKG-23]`) |
| Machine code | `--target native` writes one executable for x86-64 Linux, which needs nothing else installed ([decision 0027](decisions/0027-the-native-target.md)). It runs the same programs with the same results, `asterion test` included, except for those that call JavaScript |
| What programs need | Arguments, input, files, time, random numbers, JSON, connections, an HTTP client and a web server with TLS and HTTP/2 |
| Calls between programs | A page and its service share an effect as their API ([decision 0026](decisions/0026-an-api-is-an-effect.md)), with values over time and a check of its versions |
| Pages | Components that keep their own state and load their own data ([decision 0028](decisions/0028-components.md)) |
| Packages | Dependencies by path and from Git with a lock file, workspaces, trust, and a comparison of public declarations |
| Tools | `asterion new`, `dev`, `fmt`, `test`, `audit`, and a language server |

`effects.md` says which effects there are, and what is missing.

## Next
The order is the order of the table. Parts that do not touch each other are built at the same time.

| Part | Result |
|---|---|
| 1. Machine code that can run for years | Executables for arm64 Linux. A limit on open connections, files and connections that close when nothing uses them, certificates that are read again, and client certificates. A panic prints the calls that led to it |
| 2. One project for a page and its service | `asterion dev` runs both, `asterion build` writes one folder for a server, and an example with sign-in, forms, and a list that changes live |
| 3. Tools | Messages that compare what is expected with what is there, and renaming in editors |
| 4. Packages with versions | Versions from the tags of Git repositories, and `asterion publish`, which refuses a version number that is too low. A registry comes later, as one more source with the same rules |
| 5. PostgreSQL | An effect with typed rows, transactions, and migrations |
| 6. Kafka and DynamoDB | The same, once PostgreSQL has shown the shape |

Speed is work beside these parts, not a part of its own. What is slower than Node on the same program is worth fixing. Longer measurements need a reason.

## Open Questions
- **One runtime for each core.** The web server spends about 30 percent more processor time per request than one written by hand in Rust when it uses four cores, because requests move between cores. A separate runtime for each core would end that. Then one slow request holds up every connection of its core, and the tasks of a request cannot use other cores.

## Then
We decide from what we learned. `later/` contains ideas that are already worked out. None of them is promised, so nothing that ordinary programs need may be only there: it has a step in this plan. The trait `Hash` is there as well, because only hash collections need it.
