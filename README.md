# Asterion

A small, strictly typed language for applications, in which the type of every function says what it can do. It compiles services and commands to executables for Linux, and pages to JavaScript for a browser.

<!-- from: examples/bill/src/main.ast -->
```ml
/// Somebody who answers questions.
effect Ask {
  fn text(question: String) -> String
}

/// What each person pays, in whole cents.
fn share() -> Decimal does Ask, Fail[Mistake] {
  let total = Ask.text("Total?")
  let people = Ask.text("People?")
  let amount = (try Decimal.parse(total)).ok().or_fail(NotAnAmount(total))
  let count = (try i64.parse(people)).unwrap_or(0)
  if count < 1 { Fail.raise(NotAGroup(people)) }
  amount.divided(Decimal.from(count), 2).or_fail(NotAGroup(people))
}

fn main() {
  let each = asking { share() }
  print_line("Each one pays ${each}.")
}

/// Runs `share` with these answers, and gives its result.
fn answered(total: String, people: String) -> Result[Decimal, Mistake] {
  handle try share() {
    Ask.text(question) => resume(if question == "Total?" { total } else { people })
  }
}

test "a bill is shared in whole cents" {
  assert(answered("84.50", "4").map(fn(each) "${each}") == Ok("21.13"))
}
```

`share` can ask and can fail with a `Mistake`, and nothing else: it cannot read a file or send a request, and the compiler checks this. `Ask` says what can be asked for, and a **handler** decides how: here the test answers by itself, and in the program a person does, in the terminal. The whole program is [`examples/bill`](examples/bill/src/main.ast).

There is no `null`, a function that can fail says so in its type, and nothing changes a value that somebody else holds.

## Install
You need Linux, a C compiler, [Rust](https://rustup.rs), [`just`](https://just.systems), and, for the tests of pages, [Node](https://nodejs.org). In a copy of this repository:

```text
just install
asterion new hello
asterion run hello
asterion test hello
```

`just install` puts `asterion`, and `ast` as a short name for it, into the folder of Cargo.

## A Page and Its Service
```text
asterion dev examples/guest_book
```

This builds a page and the service behind it, and prints an address to open. The page asks the service through an effect that both share, so the compiler checks the calls on both sides, and a test uses the page without a browser. A change of a file is on the page a moment later. `asterion build examples/guest_book` writes a folder with one executable and the files of the page. [`examples/projects_board`](examples/projects_board) is a larger one, with accounts and a list that stays current on every open page.

## What Works
- **The language**: records, sum types, `match`, generics, traits, effects and handlers, failures, tasks, and channels
- **Programs**: options with help, files, settings, other programs, dates and time zones, and logs, as one executable for x86-64 or arm64 Linux that needs nothing else installed, or as a container image
- **Services**: a web server and a client with TLS, HTTP/2, WebSockets, and events, gRPC, signing in with a password or at a provider, metrics, traces, and profiles
- **Data**: JSON, TOML, YAML, CSV, exact decimal numbers, PostgreSQL, SQLite, Redis, Kafka, DynamoDB, and object storage
- **Pages**: components with state and data, written first by the server if you want, and tested without a browser
- **Packages**: from folders and Git repositories, with a lock file, and a list of what each one can do
- **Tools**: checking, tests with coverage, running again after each change, a debugger, documentation in the terminal and as a website, formatting, and a language server for editors

## What Does Not Yet
- The language still changes, also in ways that break programs. There is no release.
- There is nothing to download that is already built.
- There is no place where packages are published, and there are few packages.
- The library for pages, `ui`, is an example in this repository and not a part of the standard library.
- A panic in the code for one request ends the whole service, so something has to start it again. When a service is asked to stop, it does not wait for requests that still run.
- Programs run on Linux only. There are none for macOS or Windows.

[The plan](design/plan.md) says what comes next.

## Read On
1. [Start](docs/0-start.md): three whole programs, for people who know another language
2. [The language](docs/1-language.md): everything that you can write, with examples. Most programs need its first six parts
3. [Services](docs/8-services.md): web servers, databases, signing in, logs, and running it all
4. [The tools](docs/7-tools.md): checking, watching, reading documentation, debugging, and trying a few lines
5. [The library](docs/4-library.md): every type and function, and [which of them can stop a program](docs/5-safe.md)
6. [Mistakes](docs/9-mistakes.md): what the most common messages mean, and [words](docs/3-words.md), every technical one in a sentence or two

[The compiler](docs/2-compiler.md) says what happens to your code, step by step. The exact rules are in [`design/spec/`](design/spec/00-conventions.md); you do not need them to write programs. To work on Asterion itself, read [`AGENTS.md`](AGENTS.md).

## License
Asterion is free to use, change, and share, also in products that are sold. You choose which of two licenses applies: [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE). What you contribute to Asterion is under both, unless you say otherwise.
