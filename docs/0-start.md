# Start

From nothing to a program with tests, and then to a page with its own service, in about 15 minutes. You need to know another language, such as TypeScript, Go, or Python, and nothing about effects.

Every program here is whole, and is also a folder in [`examples/`](../examples): [`bill`](../examples/bill) and [`guest_book`](../examples/guest_book). The tests of the repository run them.

## 1. Install
You need Linux, a C compiler, [Rust](https://rustup.rs), [`just`](https://just.systems), and [Node](https://nodejs.org), which runs the tests of pages. Then, in a copy of this repository:

```text
just install
```

This compiles everything, which takes a few minutes. After it, `asterion --help` lists the commands. Now make a program, run it, and run its test:

```text
$ asterion new bill
$ asterion run bill
Hello, world!
$ asterion test bill
ok main: the greeting names who it greets
1 of 1 tests passed
```

`bill` is a folder with two files that matter: `asterion.toml` with the name of the package, and `src/main.ast` with the code. `asterion fmt bill` formats the code. `asterion run hello.ast` runs a single file without a folder, and `asterion test bill --watch` runs the tests again whenever you save.

`asterion doc` shows what the library has: `asterion doc text split`, or `asterion doc list.map`.

## 2. What You Know, and How It Is Written Here
| Elsewhere | Here |
|---|---|
| `const x = 1`, `x := 1` | `let x = 1` |
| A variable that changes | `let mut count = 0`, and later `count = count + 1` |
| `for (const x of items)`, `range(3)` | `for x in items { ... }`, `for i in 0..3 { ... }` |
| `while`, `break`, `continue`, `return` | The same words. The last line of a function is its result, so `return` is only for leaving early |
| `a ? b : c` | `if a { b } else { c }`, which is a value |
| `a and b`, `not a` | `a && b`, `!a` |
| `switch` | `match`, which has to cover every case |
| Text with values | `"Hello, ${name}!"`. Texts are not joined with `+` |
| `null`, `nil` | `Option[T]`: `Some(value)` or `None` |
| `throw`, `raise`, `if err != nil` | `Fail.raise(problem)`, and `does Fail[Problem]` in the type of the function |
| `try` and `catch` | `match try f() { Ok(value) => ..., Err(problem) => ... }` |
| `x => x + 1`, `lambda` | `fn(x) x + 1` |
| `string[]`, `[]string`, `list[str]` | `Array[String]` |
| `items.push(x)`, `append` | `items = items.push(x)`: nothing changes a value that others may see |
| An interface, a struct, a dataclass | `type User = { name: String, age: i32 }` |
| `==` for two records, printing one | `deriving (Eq, Debug)` after the type, then `a == b` and `print_line(user.debug())` |
| `int(text)`, `Number(text)` | `i32.parse(text)`, which can fail |
| Numbers of two types in one sum | They are converted first: `count.to_f64()`, or `count.try_to_i32()`, which is an `Option` if not every number fits |
| `async`, `await` | Nothing: a call waits for its result |
| `export` | `pub` |
| `console.log(x)` or `print(x)` in the middle of code, to find a mistake | `echo(x)`: it shows the place, the code, and the value, and gives the value back |
| `# comment` | `// comment`, and `/// ...` above what it describes |

If you write the words of the other language, the compiler says what to write. [The language](1-language.md) explains each part, and [the library](4-library.md) lists every type and function.

## 3. A Program With an Effect
Put this into `bill/src/main.ast`. It asks for the total of a bill and the number of people:

<!-- file: examples/bill/src/main.ast -->
```ml
/// Shares a bill: asks for the total and the number of people, and says what each one pays.

import std/decimal with Decimal

/// Somebody who answers questions.
effect Ask {
  fn text(question: String) -> String
}

/// What can be wrong with an answer.
type Mistake =
  | NotAnAmount(String)
  | NotAGroup(String)
  deriving (Eq, Debug)

impl Display for Mistake {
  fn display(self) -> String {
    match self {
      NotAnAmount(text) => "`${text}` is not an amount, such as 84.50"
      NotAGroup(text) => "`${text}` is not a number of people"
    }
  }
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

/// Runs `body` with answers from the terminal.
fn asking[T, E](body: fn() -> T does (Ask, E)) -> T does Console, E {
  handle body() {
    Ask.text(question) => {
      print("${question} ")
      resume(Console.read_line().unwrap_or("").trim())
    }
  }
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

test "a wrong answer is a mistake that names it" {
  assert(answered("a lot", "4") == Err(NotAnAmount("a lot")))
  assert(answered("84.50", "0") == Err(NotAGroup("0")))
}
```

```text
$ asterion run bill
Total? 84.50
People? 4
Each one pays 21.13.
$ asterion run bill
Total? 84.50
People? us
error: `us` is not a number of people
```

The part to look at is the first line of each function:

- `share() -> Decimal does Ask, Fail[Mistake]` gives an amount, asks questions, and can fail with a `Mistake`. It can do nothing else: no files, no network, no clock. If you call `print_line` in it, the compiler asks you to add `Console` to its type.
- `effect Ask` says what can be asked for, and not how. Who calls `share` decides that with a **handler**: `handle code { ... }` has a clause for each operation, and `resume(x)` goes on where the operation was called, with `x` as its result.
- `asking` is the handler of the real program, which uses the terminal. `answered` is the one of the tests, which knows the answers already. `share` is the same code in both, so the test needs no terminal and no mocks.
- `main` is the one function that need not say what it does, because nobody calls it. `asterion build bill` says it instead: `the program uses Console`. `Ask` is not in that list, because `asking` handled it. You can also write it down, as in `fn main() -> Unit does Console, Fail[Mistake]`, and then anything else is an error.
- A failure that leaves `main` is written to the error output, and the program ends with exit code 1. That is also how a command says that something is wrong; there is no `exit`.

`asterion test bill` runs both tests. A test can handle the effects of the system, such as `Console`, in the same way.

Arguments come from `Env.args()` of `std/env`, and are written after the folder: `asterion run bill 84.50`. `asterion build bill` writes `bill/dist/bill`, one executable for this machine that needs nothing else.

## 4. A Page and Its Service
The page talks to its service through an effect as well. So there are three packages: one that declares the effect, the page, and the service. `asterion new guest_book --app` makes the whole workspace at once, with one call from the page to the service. Below, make a folder for them by hand, with an `asterion.toml` that says what they are:

```text
$ mkdir guest_book && cd guest_book
$ printf '[workspace]\npackages = []\n' > asterion.toml
$ asterion new guests_api --library
$ asterion new guests_page
$ asterion new guests_service
```

`asterion new` added each package to the list. The rest of the file says that they belong together, and through which variables of the environment the service learns its address and where the files of the page are:

```toml
[workspace]
packages = ["guests_api", "guests_page", "guests_service"]

[app]
page = "guests_page"
service = "guests_service"
address = "GUESTS_ADDRESS"
files = "GUESTS_FILES"
```

This is `guests_api/src/lib.ast`. `deriving (Remote(all))` writes the code that carries the calls over HTTP, and says that `all` only reads:

<!-- file: examples/guest_book/guests_api/src/lib.ast -->
```ml
/// What the page can ask of the service.

import std/remote with Api

pub effect Guests {
  /// The names in the guest book, the first one first.
  fn all() -> Array[String]
  /// Writes a name into the guest book. Fails with the reason if it is none.
  fn sign(name: String) -> Unit does Fail[String]
} deriving (Remote(all))

/// Where the service answers calls of `Guests`.
pub fn api() -> Api { Api { path: "/api/guests", version: "1" } }

/// The name in `text`, without spaces around it.
pub fn checked(text: String) -> String does Fail[String] {
  let name = text.trim()
  if name.is_empty() { Fail.raise("Write a name first.") }
  if name.char_count() > 40 { Fail.raise("A name has at most 40 characters.") }
  name
}

test "a name is needed" {
  assert((try checked(" Ada ")) == Ok("Ada"))
  assert((try checked("  ")) == Err("Write a name first."))
}
```

`[app]` above already says that `guests_page` is for the browser, and the service becomes one executable; a page that is no part of an app says it with `targets = ["browser"]`. Add this to the `asterion.toml` of `guests_page` and to that of `guests_service`:

```toml
[dependencies]
guests_api = { path = "../guests_api" }
```

`guests_page/src/main.ast` is the page. `load` asks the service for data, and `state` is what the page remembers. `form(sign)` runs `sign` when somebody presses the button of `submit`, or Enter:

<!-- file: examples/guest_book/guests_page/src/main.ast -->
```ml
/// The page: the names in the guest book, and a field for one more.

import guests_api with Guests
import std/page/components with View, ask, field, form, state, submit
import std/page/data with load
import std/page/intent
import std/page/routes with Routes, route
import std/page/screen

fn guest_book() -> Unit does View {
  let guests = load(Guests.exchange) { Guests.all() }
  let name = state("")
  let problem = state("")
  let sign = fn() {
    let written = name.now()
    let signed = ask(Guests.exchange) { Guests.sign(written) }
    match signed {
      Ok(()) => {
        name.set("")
        problem.set("")
        guests.reload()
      }
      Err(reason) => problem.set("${reason}")
    }
  }
  intent.screen("Guest book") {
    match guests.now() {
      Loading => intent.state("One moment...")
      Failed(problem) => intent.problem("${problem}")
      Loaded(names) => for name in names { intent.line(name) }
    }
    form(sign) {
      field("Your name", name.now(), fn(text) name.set(text))
      submit("Sign")
    }
    if problem.now() != "" { intent.problem(problem.now()) }
  }
}

pub fn app() -> Routes { routes.routes([route("/", guest_book)]) }

fn main() { screen.run(app()) }
```

It also needs a file `guests_page/index.html`. Copy [the one of the example](../examples/guest_book/guests_page/index.html), or start `asterion dev` without it, and it shows you one.

`guests_service/src/main.ast` handles the same effect with the real names. `with in_memory` puts the rest of `main` under this handler:

<!-- file: examples/guest_book/guests_service/src/main.ast -->
```ml
/// The service: keeps the names while it runs, and sends the files of the page.

import guests_api with Guests
import std/env with Env
import std/http
import std/http/route
import std/remote

/// Runs `body` with a guest book in memory.
fn in_memory[T, E](body: fn() -> T does (Guests, E)) -> T does E {
  let mut names: Array[String] = []
  handle body() {
    Guests.all() => resume(names)
    Guests.sign(text) => {
      let checked = try guests_api.checked(text)
      if let Ok(name) = checked { names = names.push(name) }
      resume(checked.map(fn(_) ()))
    }
  }
}

fn main() {
  let folder = Env.var("GUESTS_FILES")
  with in_memory
  http.serve(Env.var("GUESTS_ADDRESS"), [
    remote.route(guests_api.api(), Guests.serve),
    route.files("/", folder),
  ])
}

test "a name that was signed is in the book" {
  let names = in_memory {
    let _ = try Guests.sign(" Ada ")
    let _ = try Guests.sign("")
    Guests.all()
  }
  assert(names == ["Ada"])
}
```

```text
$ asterion dev
wrote ./guests_page/dist/main.js
wrote ./guests_service/dist/guests_service
the service listens at 127.0.0.1:36291
serving http://127.0.0.1:8080/
```

Open the last address and sign. When you change a file, `asterion dev` builds what the change touches and loads the page again; a mistake is shown over the page. `asterion build` writes the folder `dist` with the executable of the service and the files of the page, and prints how to start it.

A test uses the page as a person does, without a browser. It is `guests_page/src/main_test.ast`; a module whose name ends in `_test` is only for tests:

<!-- file: examples/guest_book/guests_page/src/main_test.ast -->
```ml
/// The page as a person uses it, with a service that is only a handler in this process.

import guests_api with Guests
import main
import std/http with Request, Response
import std/remote
import std/page/visit

fn answer(request: Request) -> Response does Guests {
  remote.answer(guests_api.api(), request, Guests.serve).unwrap_or(http.response(404, ""))
}

test "a person signs, and sees the name" {
  let mut names = ["Ada"]
  handle http.answered(answer, fn() {
    let page = visit.open(main.app(), "/").type_into("Your name", "Bo").press("Enter")
    assert(page.shows("Ada") && page.shows("Bo"))
    assert(page.click("Sign").shows("Write a name first."))
  }) {
    Guests.all() => resume(names)
    Guests.sign(name) => {
      let checked = try guests_api.checked(name)
      if let Ok(name) = checked { names = names.push(name) }
      resume(checked.map(fn(_) ()))
    }
  }
}
```

`asterion test` in `guest_book` runs the tests of all three packages.

### What a page is made of
| Word | Module | What it does |
|---|---|---|
| `state(first)` | `std/page/components` | What the page remembers: `now`, `set`, and `change` |
| `query(name, first)`, `stored(name, first)` | `std/page/components` | The same, kept in the address or in the browser |
| `form(run) { ... }`, `submit(label)` | `std/page/components` | Fields that are sent together, also with Enter |
| `field`, `long_field`, `secret_field`, `checkbox`, `choice` | `std/page/components` | What people type into, tick, and choose from |
| `button`, `link`, `on_key(name) { ... }`, `focus(label)` | `std/page/components` | What people press, and where the focus goes |
| `ask(Api.exchange) { ... }` | `std/page/components` | One call of the service, in the code of a form or a button. Read a state before the block, and use the value in it |
| `keyed(key) { ... }` | `std/page/components` | Around each item of a list that has a state of its own |
| `load`, `live`, `reload` | `std/page/data` | Data of the service; `live` also follows its changes |
| `screen`, `section`, `list`, `row`, `line`, `problem` | `std/page/intent` | What is on the page, without how it looks |
| `visit.open`, `type_into`, `press`, `click`, `shows` | `std/page/visit` | A page in a test |

[The library for pages](6-pages.md) lists every public function with its description.

## 5. Where to Go On
- [`examples/projects_board`](../examples/projects_board) is the same shape with accounts, sign-in, and a list that stays current on every open page.
- [`examples/orders_database`](../examples/orders_database) is a service with Postgres and Redis.
- [`examples/notes_database`](../examples/notes_database) is a small one with SQLite, which is one file to run.
- [The language](1-language.md) explains everything in order; most programs need its parts 1 to 6.
- [The tools](7-tools.md) for every day: checking, watching, documentation, and trying a few lines.
- `asterion explain EFF-06` shows the rule behind a message.
- `asterion debug` starts a debugger with your program. [The language](1-language.md) shows a session.
- [`editors/`](../editors) has syntax colors for editors, and `asterion lsp` is the language server.
