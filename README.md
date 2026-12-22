# Asterion

A small, strictly typed language for applications, in which the type of every function says what it can do. It compiles services and commands to executables for Linux, and pages to JavaScript for a browser.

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

fn main() -> Unit does Console, Fail[Mistake] {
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

`just install` puts `asterion`, and `ast` as a short name for it, into the folder of Cargo. There is nothing to download that is already built.

## A Page and Its Service
```text
asterion dev examples/guest_book
```

This builds a page and the service behind it, and prints an address to open. The page asks the service through an effect that both share, so the compiler checks the calls on both sides, and a test uses the page without a browser. A change of a file is on the page a moment later. `asterion build examples/guest_book` writes a folder with one executable and the files of the page. [`examples/projects_board`](examples/projects_board) is a larger one, with accounts and a list that stays current on every open page.

## What Works
- **The language**: records, sum types, `match`, generics, traits, effects and handlers, failures, tasks, and channels
- **Programs**: files, arguments, the clock, random numbers, network connections, an HTTP client, and a web server with TLS and HTTP/2, as one executable for x86-64 or arm64 Linux
- **Data**: JSON, exact decimal numbers, dates and time zones, Postgres, SQLite, Redis, Kafka, and DynamoDB
- **Pages**: components with state and data, written first by the server if you want, and tested without a browser
- **Packages**: from folders and Git repositories, with a lock file, and a list of what each one can do
- **Tools**: checking, tests with coverage, running again after each change, documentation in the terminal and as a website, formatting, `asterion dev`, and a language server for editors

## What Does Not Yet
- The language still changes, also in ways that break programs.
- There is no place where packages are published, and there are few packages.
- The library for pages, `ui`, is an example in this repository and not a package with versions.
- There are no executables for macOS or Windows. Asterion has only been tried on Linux.

[The plan](design/plan.md) says what comes next.

## Read On
1. [Start](docs/0-start.md): two whole programs in 15 minutes, for people who know another language
2. [The language](docs/1-language.md): everything you can write, with examples
3. [The library](docs/4-library.md): every type and function, and [which of them can stop a program](docs/5-safe.md)
4. [The tools](docs/7-tools.md): checking, watching, reading documentation, and trying a few lines
5. [Words](docs/3-words.md): every technical word, in a sentence or two
6. [The compiler](docs/2-compiler.md): what happens to your code, step by step

The exact rules are in [`design/spec/`](design/spec/00-conventions.md), and `asterion explain MOD-05` shows one. You do not need them to write programs. To work on Asterion itself, read [`AGENTS.md`](AGENTS.md); `just check` runs all checks and tests.

## License
Asterion is free to use, change, and share, also in products that are sold. You choose which of two licenses applies: [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE). What you contribute to Asterion is under both, unless you say otherwise.
