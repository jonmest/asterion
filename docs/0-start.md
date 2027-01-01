# Start

From nothing to a program that you can use, then to one with tests that need nothing outside, and then to a page with its own service. You need to know another language, such as TypeScript, Go, or Python.

Every program here is whole, and is also a folder in [`examples/`](../examples): [`spending`](../examples/spending), [`bill`](../examples/bill), and [`guest_book`](../examples/guest_book). The tests of the repository run them.

## 1. Install
You need Linux on x86-64 or arm64, and nothing else. An x86-64 processor has to be of the level x86-64-v3, as nearly all of the last ten years are. Some cheap ones are not, such as many called Celeron or Pentium. A program says so if it is started on one of those.

```text
curl -fsSLO https://github.com/jonmest/asterion/releases/latest/download/install.sh
sh install.sh
```

This puts the programs into `~/.local/bin`, which takes 90 MB. If that folder is not in your PATH, the script shows the line to add. After it, `asterion --help` lists the commands. `ast` is a short name for `asterion`.

- `wget` in place of `curl -fsSLO` does the same.
- `sh install.sh --to /usr/local/bin`, as root, installs for everybody on the machine.
- Running the script again installs the newest version, and `--version 0.1.0` one that you name.
- To remove Asterion, delete `asterion`, `ast`, and `asterion-start*` in that folder, and `~/.cache/asterion`.
- Some commands use a program of the system: the tests of pages [Node](https://nodejs.org) 20.11 or later, packages from Git `git`, and the debugger `gdb` or `lldb`.

**From the source:** There is no release yet, so the lines above work only from 0.1.0 on. Until then you need a C compiler, `clang++`, [Rust](https://rustup.rs), and [`just`](https://just.systems) as well. In a copy of this repository, `just install` compiles everything, which takes a few minutes.

## 2. A Program That Does Something
Make a program and run it:

```text
$ asterion new spending
$ asterion run spending
Hello, world!
```

`spending` is a folder with two files that matter: `asterion.toml` with the name of the program, and `src/main.ast` with the code. Put this into `src/main.ast`. It reads a file with what you bought, and adds it up:

<!-- file: examples/spending/src/main.ast -->
```ml
/// Adds up what was spent. Each line of the file is a purchase, such as `tea, 4.50`.

import std/core/decimal (Decimal)
import std/system/env (Env)
import std/system/files

type Purchase = { what: String, price: Decimal } deriving (Eq, Debug)

/// Reads one line.
fn purchase(line: String) -> Purchase does Fail[String] {
  let Some((what, text)) = line.split_once(",") else { Fail.raise("`${line}` has no comma") }
  let price = Decimal.parse(text.trim()).ok_or("`${line}` has no price")?
  Purchase { what: what.trim(), price }
}

fn total(purchases: Array[Purchase]) -> Decimal {
  let mut sum = Decimal.zero()
  for purchase in purchases { sum += purchase.price }
  sum
}

fn main() {
  let file = Env.arguments().first().ok_or("name a file, as in `asterion run spending week.txt`")?
  let purchases = files.read_text(file)?.lines().map(purchase)?
  print_line("${purchases.len()} purchases, ${total(purchases).to_fixed(2)} together")
  for (what, group) in purchases.group_by(fn(purchase) purchase.what) {
    print_line("${what}: ${total(group).to_fixed(2)}")
  }
}

test "a line becomes a purchase" {
  assert(purchase("tea, 4.50")? == Purchase { what: "tea", price: decimal"4.5" })
}

test "a line without a price says what is wrong" {
  assert(purchase("tea") == Err("`tea` has no comma"))
  assert(purchase("tea, much") == Err("`tea, much` has no price"))
}
```

Write a file `spending/week.txt` with a purchase on each line:

```text
tea, 4.50
bread, 3.20
tea, 4.50
```

What stands after the folder is for the program. In `wrong.txt`, the comma after `bread` is missing:

<!-- in: examples -->
```text
$ asterion run spending spending/week.txt
3 purchases, 12.20 together
bread: 3.20
tea: 9.00
$ asterion run spending
error: name a file, as in `asterion run spending week.txt`
$ asterion run spending spending/wrong.txt
error: `bread 3.20` has no comma
```

What is new, from the top:

- `import std/system/files` makes `files.read_text` known. If you forget a line, the message says which one to add.
- A function says what it takes and what it gives. `purchase` gives a `Purchase` and can **fail** with a text: `does Fail[String]`. Nothing fails without saying so.
- `let` gives a value a name, and `let mut` makes a variable that can change. The last line of a function is its result.
- `let Some((what, text)) = ... else { ... }` takes a value apart. `split_once` gives `None` if there is no comma, and then the code after `else` runs. There is no `null`.
- `Decimal.parse` can fail, so it gives a `Result`: the number, or what is wrong. `.ok_or(text)` puts a text of our own in place of what is wrong, and `?` takes the number out, or ends `purchase` with the failure. `files.read_text(file)?` does the same. `map(purchase)` can fail because `purchase` can, so it has a `?` too.
- `main` says nothing about what it does, because nobody calls it. A failure that nobody caught ends the program with its text and exit code 1.
- A `test` stands beside the code that it checks:

<!-- in: examples -->
```text
$ asterion test spending
ok main: a line becomes a purchase
ok main: a line without a price says what is wrong
2 of 2 tests passed
```

`asterion check spending` lists the mistakes in the code without running it, and `asterion test spending --watch` runs the tests again after each change. `asterion fmt spending` formats the code. `asterion build spending` writes `spending/dist/spending`, one executable that needs nothing else.

`asterion doc` shows what the library has: `asterion doc split_once`, `asterion doc group_by`, or `asterion doc std/system/files` for a whole module. It also takes your own words: `asterion doc read a file` names the functions that do it, and `asterion doc send mail` says that there is none, and what to do instead.

## 3. What You Know, and How It Is Written Here
| Elsewhere | Here |
|---|---|
| `const x = 1`, `x := 1` | `let x = 1` |
| A variable that changes | `let mut count = 0`, and later `count += 1` |
| `for (const x of items)`, `range(3)` | `for x in items { ... }`, `for i in 0..3 { ... }` |
| `while`, `break`, `continue`, `return` | The same words. The last line of a function is its result, so `return` is only for leaving early |
| `a ? b : c` | `if a { b } else { c }`, which is a value |
| `a and b`, `not a` | `a && b`, `!a` |
| `switch` | `match`, which has to cover every case |
| Text with values | `"Hello, ${name}!"`. Texts are not joined with `+` |
| Backquotes or `"""` for text over several lines | `"""`, then the text on lines of its own. The indentation of the last `"""` is taken away |
| `null`, `nil` | `Option[T]`: `Some(value)` or `None` |
| `throw`, `raise`, `if err != nil` | `Fail.raise(problem)`, and `does Fail[Problem]` in the type of the function |
| `try` and `catch`, `except` | `match f() { Ok(value) => ..., Err(problem) => ... }`, and `attempt { ... }` for several calls |
| `return err`, `?` of Rust | `f()?` |
| `x => x + 1`, `lambda` | `fn(x) x + 1` |
| `string[]`, `[]string`, `list[str]` | `Array[String]` |
| `items.push(x)`, `append` | `items = items.push(x)`: nothing changes a value that others may see |
| A struct, a dataclass, an object type | `type User = { name: String, age: i32 }` |
| An enum, a union | `type Status = Open \| Paid(Date)` |
| An interface | `trait`, for the few times that you need one ([part 9](1-language.md#9-traits)) |
| `==` for two records, printing one | `deriving (Eq, Debug)` after the type, then `a == b` and `print_line(user.debug())` |
| `int(text)`, `Number(text)` | `i32.parse(text)`, which can fail |
| Numbers of two types in one sum | They are converted first: `count.to_f64()`, or `count.try_to_i32()`, which is an `Option` if not every number fits |
| `async`, `await` | Nothing: a call waits for its result |
| `export` | `pub` |
| `console.log(x)` or `print(x)` in the middle of code, to find a mistake | `echo(x)`: it shows the place, the code, and the value, and gives the value back |
| `# comment` | `// comment`, and `/// ...` above what it describes |

If you write the words of the other language, the compiler says what to write. [The language](1-language.md) explains each part, and [the library](4-library.md) lists every type and function.

## 4. A Program With an Effect of Its Own
This program asks for the total of a bill and the number of people. The question is how a test can answer in place of a person. Here, asking is an **effect**. `asterion new bill`, and this in `bill/src/main.ast`:

<!-- file: examples/bill/src/main.ast -->
```ml
/// Shares a bill: asks for the total and the number of people, and says what each one pays.

import std/core/decimal (Decimal)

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
  let amount = Decimal.parse(total).ok_or(NotAnAmount(total))?
  let count = i64.parse(people).unwrap_or(0)
  if count < 1 { Fail.raise(NotAGroup(people)) }
  amount.divide(Decimal.new(count), 2).ok_or(NotAGroup(people))?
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
  let each = asking { share()? }?
  print_line("Each one pays ${each}.")
}

/// Runs `share` with these answers, and gives its result.
fn answered(total: String, people: String) -> Result[Decimal, Mistake] {
  handle share() {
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

<!-- in: examples, typing: 84.50|4|84.50|us -->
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
- `asterion build bill` says what the whole program can do: `the program uses Console`. `Ask` is not in that list, because `asking` handled it.

Take effects of your own for what your program needs from outside, such as a store, a mail service, or a person. The library has effects for the rest: `Files`, `Http`, `Clock`, and others, each with a handler for tests.

## 5. A Page and Its Service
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

This is `guests_api/src/guests.ast`. Every operation says `Fail[CallProblem]`, because a call to another program may not get through. What the service says if it does is the result, as the `Result` of `sign`. `api` says where the service answers, and that `all` only reads:

<!-- file: examples/guest_book/guests_api/src/guests.ast -->
```ml
/// What the page can ask of the service.

import std/net/remote (Api, CallProblem)

pub(pkg) effect Guests {
  /// The names in the guest book, the first one first.
  fn all() -> Array[String] does Fail[CallProblem]
  /// Writes a name into the guest book. Fails with the reason if it is none.
  fn sign(name: String) -> Result[Unit, String] does Fail[CallProblem]
}

/// Where the service answers calls of `Guests`.
pub(pkg) let api: Api = remote.api("/api/guests", version: "1", reads: ["all"])

/// The name in `text`, without spaces around it.
pub(pkg) fn checked(text: String) -> String does Fail[String] {
  let name = text.trim()
  if name.is_empty() { Fail.raise("Write a name first.") }
  if name.char_len() > 40 {
    Fail.raise("A name has at most 40 characters.")
  }
  name
}

test "a name is needed" {
  assert(checked(" Ada ") == Ok("Ada"))
  assert(checked("  ") == Err("Write a name first."))
}
```

`asterion api write guests_api` writes `guests_remote.ast` beside it, with two functions that you can read: `at` sends the calls over HTTP, and `answer` answers them. Run it again after a change of the effect; every other command says so if you forget it. `guests_api/src/lib.ast` says what the other packages see:

<!-- file: examples/guest_book/guests_api/src/lib.ast -->
```ml
/// What the page can ask of the service.

pub import guests (Guests, checked)
pub import guests_remote (answer, at)
```

`[app]` above already says that `guests_page` is for the browser, and the service becomes one executable; a page that is no part of an app says it with `targets = ["browser"]`. Add this to the `asterion.toml` of `guests_page` and to that of `guests_service`:

```toml
[dependencies]
guests_api = { path = "../guests_api", allows = ["Http"] }
```

`allows` says what the package may do: `at` sends requests. The service only uses `answer`, which sends none, so its line can do without.

`guests_page/src/main.ast` is the page. `load` asks the service for data, with `guests_api.at(remote.here)` for the service that the page came from. `state` is what the page remembers. `show` draws the data once it is there. `form(sign)` runs `sign` when somebody presses the button of `submit`, or Enter, and says why if it fails:

<!-- file: examples/guest_book/guests_page/src/main.ast -->
```ml
/// The page: the names in the guest book, and a field for one more.

import std/net/remote
import std/web/page (
  PageRoute,
  View,
  field,
  form,
  h1,
  li,
  load,
  route,
  show,
  state,
  submit,
  text,
  ul,
)
import std/web/page/browser

import guests_api (Guests)

fn guest_book() -> Unit does View {
  let guests = load {
    with guests_api.at(remote.here)
    Guests.all()?
  }

  let name = state("")

  // A failure, such as a name that is empty, stands at the end of the form.
  let sign = fn() {
    let written = name.get()
    with guests_api.at(remote.here)
    Guests.sign(written)??
    name.set("")
    guests.reload()
  }

  h1 { text("Guest book") }
  show(guests, fn(names) {
    ul {
      for name in names { li { text(name) } }
    }
  })

  form(sign) {
    field("Your name", name)
    submit("Sign")
  }
}

pub fn app() -> Array[PageRoute] { [route("/", guest_book)] }

fn main() { browser.run(app()) }
```

It also needs a file `guests_page/index.html`. Copy [the one of the example](../examples/guest_book/guests_page/index.html), or start `asterion dev` without it, and it shows you one.

`guests_service/src/main.ast` handles the same effect with the real names. `with guests_in_memory` puts the rest of `main` under this handler:

<!-- file: examples/guest_book/guests_service/src/main.ast -->
```ml
/// The service: keeps the names while it runs, and sends the files of the page.

import std/net/http (path)
import std/net/http/static
import std/observe/log
import std/system/env (Env)

import guests_api (Guests)

/// Runs `body` with a guest book in memory.
fn guests_in_memory[T, E](body: fn() -> T does (Guests, E)) -> T does E {
  let mut names: Array[String] = []
  handle body() {
    Guests.all() => resume(Ok(names))
    Guests.sign(text) => {
      let checked = guests_api.checked(text)
      if let Ok(name) = checked { names = names.push(name) }
      resume(Ok(checked.map(fn(_) ())))
    }
  }
}

fn main() {
  with log.to_standard_error
  let folder = Env.variable("GUESTS_FILES")?
  with guests_in_memory
  http.serve(Env.variable("GUESTS_ADDRESS")?, fn(request) match request.path()? {
    path"/api/guests/${..}" => guests_api.answer(request)
    path"/${..rest}" => static.file(request, folder, rest.steps())?
  })?
}

test "a name that was signed is in the book" {
  with guests_in_memory
  assert(Guests.sign(" Ada ")?.is_ok() && Guests.sign("")?.is_err())
  assert(Guests.all()? == ["Ada"])
}
```

```text
$ asterion dev
wrote ./guests_page/dist/main.js
2026-12-30T14:03:52.004000Z INFO listens address=127.0.0.1:36291
the service listens at 127.0.0.1:36291
serving http://127.0.0.1:8080/
```

Open the last address and sign. When you change a file, `asterion dev` builds what the change touches and loads the page again; a mistake is shown over the page. `asterion build` writes the folder `dist` with the executable of the service and the files of the page, and prints how to start it.

A test uses the page as a person does, without a browser. It is `guests_page/src/main_test.ast`; a module whose name ends in `_test` is only for tests:

<!-- file: examples/guest_book/guests_page/src/main_test.ast -->
```ml
/// The page as a person uses it, with a service that is only a handler in this process.

import std/async
import std/net/http
import std/web/page/visit

import guests_api (Guests)
import main

test "a person signs, and sees the name" {
  with async.simulated
  with guests_in_memory(["Ada"])
  with http.answered(guests_api.answer)
  let page = visit.open(main.app()).type_into("Your name", "Bo").press("Enter")
  assert(page.shows("Ada") && page.shows("Bo"))
  assert(page.click("Sign").shows("Write a name first."))
}

fn guests_in_memory[T, E](names: Array[String], body: fn() -> T does (Guests, E)) -> T does E {
  let mut names = names
  handle body() {
    Guests.all() => resume(Ok(names))
    Guests.sign(name) => {
      let checked = guests_api.checked(name)
      if let Ok(name) = checked { names = names.push(name) }
      resume(Ok(checked.map(fn(_) ())))
    }
  }
}
```

`asterion test` in `guest_book` runs the tests of all three packages.

The names are gone when the service ends. [Keeping Data](8-services.md#keeping-data) shows how to save them, and what to do when that fails.

### What a page is made of
Everything that a page is written with is in `std/web/page`:

| Word | What it does |
|---|---|
| `h1`, `p`, `ul`, `li`, `div`, `text`, `element(name)` | What is on the page |
| `state(first)` | What the page remembers: `get`, `set`, and `update` |
| `query(name, first)`, `stored(name, first)` | The same, kept in the address or in the browser |
| `form(run) { ... }`, `submit(label)` | Fields that are sent together, also with Enter |
| `field`, `long_field`, `checkbox`, `choice`, `file_field` | What people type into, tick, and choose from. Each shows a state |
| `draft()`, `draft.text(.title)`, `draft.field(.color)`, `draft.send(call)` | A form for a record, with the reasons beside its fields |
| `button`, `link`, `on_key(name) { ... }`, `focus(label)` | What people press, and where the focus goes |
| `dialog(label, state) { ... }`, `notice`, `problem` | What stands in front of the page, and what is read aloud |
| `with guests_api.at(remote.here)` | Before a call of the service, in the code of a form or a button. `??` after the call passes on that it did not get through, and what the service refused |
| `load`, `live`, `show`, `reload` | Data of the service; `live` also follows its changes, and `show` also says that it is on its way or why it cannot be had |
| `each(items, key, body)` | The items of a list, each with states of its own |
| `route(path, view)`, `param(name)`, `title(text)` | The pages of the app |

`browser.run(app)` of `std/web/page/browser` shows the app. `visit.open`, `type_into`, `press`, `click`, and `shows` of `std/web/page/visit` use it in a test. `server.pages` of `std/web/page/server` writes the first page in a service.

[The library for pages](6-pages.md) lists every public function with its description.

## 6. Where to Go On
- [The language](1-language.md) explains everything in the order in which you need it. Read its first six parts next.
- [Services](8-services.md) has web servers, databases, signing in, and logs.
- [The tools](7-tools.md) for every day: checking, watching, documentation, a debugger, and trying a few lines.
- [Mistakes](9-mistakes.md) has a wrong and a right program for the most common messages. `asterion doc EFF-06` shows the one for a rule.
- [`examples/projects_board`](../examples/projects_board) is a page and a service with accounts and a list that stays current on every open page. [`examples/notes_database`](../examples/notes_database) is a small service with SQLite.
- [Your editor](7-tools.md#in-your-editor): [`editors/`](../editors) has an extension for VS Code, and syntax colors for other editors. `asterion lsp` is the language server.
