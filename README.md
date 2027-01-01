# Asterion

Asterion is a functional language with typed algebraic effects and a large standard library. A function’s type lists its effects, such as querying a database or failing, and the compiler checks that list for a program and for the packages it depends on. Values are immutable, and each program compiles to a single native executable for Linux.

**[Take the tour](https://jonmest.github.io/asterion/#tour)**: sixteen programs that you can edit and run in the browser.

The web service below is complete, and everything it imports is in the standard library.

<!-- file: website/service/src/main.ast -->
```ml
import std/database (Database, DatabaseError, FromRow, sql)
import std/database/postgres
import std/encoding (Encode)
import std/net/http (Refusal, Request, Response, path)
import std/observe/log
import std/system/env (Env)

type Loan = { title: String, reader: String } deriving (Encode, FromRow)

pub type Search =
  | All
  | Late
  | Reader(String)

pub fn loans(search: Search) -> Response does Database, Fail[DatabaseError] {
  let query = match search {
    All => sql"select title, reader from loans"
    Late => sql"select title, reader from loans where due < current_date"
    Reader(name) => sql"select title, reader from loans where reader = ${name}"
  }
  let found: Array[Loan] = database.query(query)?
  http.json(found)
}

fn answer(request: Request) -> Response does Database, Fail[Refusal], Fail[DatabaseError] {
  match (request.method, request.path()?) {
    (Get, path"/loans") => loans(All)?
    (Get, path"/loans/late") => loans(Late)?
    (Get, path"/loans/${reader}") => loans(Reader(reader))?
    _ => http.not_found()
  }
}

fn main() {
  with log.to_standard_error
  with postgres.database(Env.variable("DATABASE_URL").ok_or("set DATABASE_URL")?)?
  http.serve("0.0.0.0:8080", answer)?
}
```

The clause after `does` lists the effects of `loans`: querying a database and failing with `DatabaseError`. Leaving an effect out is a compile error, and so is leaving a variant of `Search` out of the `match`.

In `main`, the `with` clause supplies a handler for the `Database` effect. Because `loans` does not name PostgreSQL, [its test](website/service/src/main_test.ast) uses `with sqlite.in_memory` in the same place and calls `loans` unchanged, without a server.

## Why it exists
Asterion is built for ordinary applications, though some of its ideas come from programming language research. It is a small ML-family language with static types: a feature has to earn its place in a real program, and there is one way to do each thing.

- **Invalid states cannot be constructed.** Algebraic data types restrict values to their valid variants, and `match` has to cover every case. There is no `null`, and there are no implicit conversions.
- **Side effects are explicit.** A function without a `does` clause performs only pure computation. At build time, the compiler reports all the system effects that a program can perform.
- **Failures cannot be ignored.** Errors propagate through the `Fail` effect, and discarding a fallible result is a compile error. Cleanup still runs when an operation fails.
- **Memory is managed automatically.** An array or map held by only one variable is changed in place, and local reassignment is restricted to `let mut`.
- **Dependencies are checked.** `asterion audit` lists the system effects that each package can use, and `asterion publish` refuses a version number that is too low for what changed.

## Standard library
- **Programs**: [command-line options](docs/1-language.md#arguments-and-options), [files](docs/1-language.md#files), [settings](docs/1-language.md#settings), [dates and time zones](docs/1-language.md#dates-and-time-zones), and [logging](docs/8-services.md#logs-numbers-and-traces)
- **Services**: an [HTTP server](docs/8-services.md#answering-requests) and [client](docs/8-services.md#asking-a-server) with [TLS](docs/8-services.md#tls), HTTP/2, and [WebSockets](docs/8-services.md#large-bodies-events-and-web-sockets), as well as [gRPC](docs/8-services.md#grpc), [sign-in](docs/8-services.md#signing-in), metrics, and tracing
- **Data**: [PostgreSQL and SQLite](docs/8-services.md#sql-databases) behind one interface, [Redis](docs/8-services.md#redis), [Kafka](docs/8-services.md#kafka), [object storage](docs/8-services.md#files-in-an-object-storage), [JSON](docs/1-language.md#json), [TOML, YAML, and CSV](docs/1-language.md#other-formats), and exact [decimal arithmetic](docs/1-language.md#numbers)

The parts that are hard to get right come from established Rust and C libraries, such as [hyper](https://hyper.rs) for HTTP, [rustls](https://github.com/rustls/rustls) for TLS, and SQLite itself. Asterion has no cryptographic algorithms of its own. The layer above is written in Asterion and tested against real servers and public test suites.

The same command that builds a program also [runs its tests and measures coverage](docs/7-tools.md#see-what-the-tests-miss), formats code, [generates documentation](docs/7-tools.md#read-the-documentation), and provides a [debugger](docs/7-tools.md#step-through-a-program) and a [language server](docs/7-tools.md#in-your-editor).

## Install
There is no release yet, so Asterion must be built from source on Linux, which requires a C compiler and clang++ alongside [Rust](https://rustup.rs) and [just](https://just.systems).

```text
git clone https://github.com/jonmest/asterion
cd asterion
just install
```

The programs that it builds run on Linux on arm64, and on x86-64 with a processor of the level x86-64-v3, as nearly all of the last ten years are.

This installs `asterion`, and `ast` as a short name for it. Create a project and run its program and tests:

```text
asterion new hello
asterion run hello
asterion test hello
```

## Documentation
- [Start](docs/0-start.md) walks through three complete programs, for readers who know another language.
- [The language](docs/1-language.md) covers everything you can write, with examples. Most programs need only its first six parts.
- [Services](docs/8-services.md) covers web servers, databases, sign-in, logging, and deployment.
- [Tools](docs/7-tools.md) covers testing, debugging, documentation, and editors.
- [The library](docs/4-library.md) documents every type and function, and [a separate page](docs/5-safe.md) lists the functions that can stop a program.
- [Mistakes](docs/9-mistakes.md) explains the most common compiler messages, and [Words](docs/3-words.md) defines the technical terms.

[The compiler](docs/2-compiler.md) describes how a program is compiled, step by step. The exact rules of the language are in the [specification](design/spec/00-conventions.md), and [the plan](design/plan.md) says what comes next. To work on Asterion itself, read [`AGENTS.md`](AGENTS.md).

## Status
The language still undergoes breaking changes. Compiled programs run on Linux only, on x86-64 and arm64. There is no package registry, and only a few packages exist.

Asterion is partly artistic expression and partly a way to explore the limits of language design. It is written with no expectation that it will be used in production, least of all for critical software. AI is used in its development.

## License
Asterion is licensed under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you choose. Contributions are under both, unless you say otherwise.
