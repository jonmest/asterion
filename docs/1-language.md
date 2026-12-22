# The Language

What Asterion looks like, from simple to special. Most programs need only parts 1 to 6. [Start](0-start.md) is the short way in: how what you know from another language is written here, and two whole programs.

The compiler checks and runs all of it.

## 1. Data
A **record** has several values together. A **sum type** is one of several cases, called variants.

```ml
type Order = { id: i32, total: i32 }

type Problem =
  | Empty
  | TooExpensive { limit: i32 }

type Ready = | Ready
```

A sum type with one variant writes `|` before it, as `Ready` does. Without the `|`, `type Step = Ready` would make `Step` another name for an existing type, so the compiler asks for the `|`.

There is no `null`. A value that may be missing is an `Option`: `Some(5)` or `None`.

A type says after `deriving` what the compiler should write for it. `Eq` lets two values be compared with `==`, `Ord` with `<` too, and `Debug` gives the text for developers, `order.debug()`:

```ml
type Size = { width: i32, height: i32 } deriving (Eq, Debug)

fn is_square(size: Size) -> Bool = size == { size with height: size.width }
```

Nothing changes after it was created. This makes a new order and leaves the old one alone:

```ml
fn discount(order: Order) -> Order {
  { order with total: order.total - 5 }
}
```

At the top level of a module, `let name: Type = value` makes a value that every function in it can use. Such a value must be **pure**: it cannot use an effect, and it is made before `main` runs. The type is written, except when the value is one plain literal such as `let limit = 10`, `let name = "tea"`, or `let rate = 0.25`, which show their type (`i32`, `String`, `f64`).

```ml
let empty_order: Order = Order { id: 0, total: 0 }

fn is_empty(order: Order) -> Bool {
  order.id == empty_order.id
}
```

## 2. Functions and `match`
The last line of a function is its result. `match` looks at which case a value is.

```ml
fn describe(problem: Problem) -> String {
  match problem {
    Empty => "The order is empty."
    TooExpensive { limit } if limit < 50 => "Far too expensive."
    TooExpensive { .. } => "Too expensive."
  }
}
```

If you forget a case, the compiler says which one. When you add a variant later, it shows you every place that has to handle it.

A function whose body is one expression can write it after `=` instead of in braces. It means the same as the block:

```ml
fn is_free(order: Order) -> Bool = order.total == 0
```

`let` gives a value a name, and `let mut` makes a variable that can get another value later. `sum += number` means `sum = sum + number`, and `-=`, `*=`, `/=`, and `%=` work the same way, also for a field, as in `state.count += 1`, and for a position in an array, as in `counts[i] += 1`. `if` and `match` are values. `for` goes through an array, a map, or a range such as `0..n`, and `while` goes on as long as its condition is true:

```ml
fn sum_of_even(numbers: Array[i32]) -> i32 {
  let mut sum = 0
  for number in numbers {
    if number % 2 != 0 { continue }   // `break` ends the loop, and `return` the function
    sum += number
  }
  sum
}

let sizes = [3, 5]
let size = if sizes.is_empty() { 0 } else { sizes[0] }
let ready = size > 0 && !(size == 5 || size == 7)
```

Words that can begin code anywhere, such as `let` and `match`, are never names. Words that mean something only at certain places, such as `type`, `test`, and `handle`, are fine as the names of variables, fields, and parameters: `event.type`.

A parameter can have a default value after `=`. A call leaves it out, or gives it by its name, so a call says only what is special about it:

```ml
fn label(text: String, size: i32 = 12, notes: Array[String] = []) -> String {
  "${text} (${size}) ${notes.len()}"
}

let small = label("Tea", size: 8)   // "Tea (8) 0"
```

A pattern can also stand after `let`. If it may not fit, `else` says what happens then. The block after `else` has to leave: with `return`, `break`, `continue`, a failure, or `panic`. So the names hold in all of the code below, which does not move to the right as it would inside of a `match`:

```ml
fn entry(line: String) -> Option[(String, i32)] {
  let [name, amount] = line.split(",") else { return None }
  let Ok(number) = try i32.parse(amount) else { return None }
  Some((name, number))
}
```

The block does not get the value that did not fit. When it needs a part of it, such as the error in an `Err`, use `match`.

Numbers of different types are never mixed on their own. `count.to_f64()` converts one if every value fits, and `count.try_to_i32()` gives an `Option` if one may not. `i32.parse(text)` reads a number, and can fail. Text with values in it is `"${name}: ${count}"`; there is no `+` for text.

You can call a function in three ways. They mean the same:

```ml
let a = discount(order)
let b = order.discount()     // works for functions in the module that defines Order
let c = order |> discount()  // works for every function
```

A function that makes a value has none to stand after, so it is called after its type, as in `Duration.seconds(5)`. A function that reaches the outside is called after what it reaches, as in `Files.read_text(path)`. Both only need the type or the effect in the import, as in `import std/files with Files`. The name before the dot says what the call is about: `Time.seconds(5)` is an error, because no `Time` goes in or comes out.

`x |> f(a)` means `f(x, a)`: what is on the left becomes the first argument, and `_` puts it somewhere else. So several steps read from left to right, without brackets inside of brackets:

```ml
let best = first.max(last).max(limit)
let same = first |> i32.max(last) |> i32.max(limit)
let capped = limit |> i32.clamp(price, 0, _)   // clamp(price, 0, limit)
```

`i32.max(last)` on its own is not a function that waits for one more number: a call always gets all of its arguments, and a closure such as `fn(x: i32) x.max(5)` is how a function with one of them fixed is written.

## 3. Effects
A function that only calculates is called **pure**. Everything else has to say what it does, after `does`:

```ml
effect Store {
  fn load(id: i32) -> Order
  fn save(order: Order) -> Unit
}

fn apply_discount(id: i32) -> Unit does Store {
  let order = Store.load(id)
  Store.save(order.discount())
}
```

`effect Store` lists what can be asked for. It does not say how it is done. `apply_discount` says: whoever calls me has to provide a `Store`.

Providing it is the job of a **handler**. This one always gives the same order, which is enough for a test:

```ml
test "a discount is saved" {
  let mut saved = 0
  handle apply_discount(1) {
    Store.load(id) => resume(Order { id, total: 20 })
    Store.save(order) => {
      saved = order.total
      resume(())
    }
  }
  assert(saved == 15)
}
```

`asterion test` runs every `test` of a package. A test can stand next to the code it checks, or in a module of its own whose name ends in `_test`, such as `order_test.ast`; such a module is left out when the program is built. `asterion test --only total` runs only the tests with `total` in their module or name. Code marked `ml` in a `///` comment is an example, which runs as a test too; [the tools](7-tools.md) have more about it.

A test can also say what holds for every input, and let the computer make up the inputs. `forall` calls a function with 100 of them:

```ml
import std/property with forall

test "a discount never makes a price larger" {
  forall(fn(price: u16) { assert(discounted(price) <= price) })
}
```

If the function fails for one, `forall` looks for a simpler one that fails as well, so the message shows `1` and not `48213`. The inputs are the same every time, until `asterion test --seed 7` asks for others. A record or a sum type gets `deriving (Arbitrary)` to be an input, and an `opaque` type writes `impl Arbitrary`, so that only values that its module allows are made.

If a clause comes to its end without `resume`, the rest of the code in the `handle` is left out, and the value of the clause is the value of the `handle`. Such a clause that ends with `()` gets a warning, because it looks as if it forgot `resume`. To stop on purpose, give a value that says so, such as `false`.

`resume(x)` means: go back to where `Store.load` was called, and continue there with `x`. A handler can do this only once for each call, because continuing the same code twice would also run its cleanup twice.

The real program uses a different handler, one that talks to a database. `apply_discount` stays the same. This is why Asterion needs no mocks and no dependency injection.

A program often needs the same effects in many places. `effect` with `=` gives them one name:

```ml
effect App = Store, Log

fn checkout(id: i32) -> i32 does App {
  Log.write("order ${id}")
  Store.load(id)
}
```

`does App` means exactly `does Store, Log`. The name has no operations of its own, and a handler still handles `Store` and `Log`.

A program starts at `main` in `src/main.ast`. What it does outside of the program, such as writing text, are **system effects**. `Console` writes and reads text:

```ml
fn main() {
  let best = 11
  print_line("Hello!")
  print_line(best)                // 11
  print_line("best: ${best}")     // best: 11
  print_line([2, 7, 9].debug())   // [2, 7, 9]
}
```

`print_line` writes the text of a value for people, which its type gives with `Display`, and a line end. `print` writes it without one. Numbers, `Bool`, `Char`, and text have `Display`. Arrays, lists, and `Option` only have `Debug`, text for developers that looks like the code, so they are written with `.debug()`. `Console`, `print`, and `print_line` need no import. The other system effects do, such as `import std/clock with Clock`, so the top of a file says what more it reaches. A test handles `Console` like any other effect, and `Console.print_line(text)` is the operation that `print_line` calls.

`main` is the only function that can leave out what it does, because nothing calls it: the compiler finds it in the code. `asterion build` and `asterion audit` print it, as in `the program uses Console`, and an editor shows it after `main()`. You can also write it, as in `fn main() -> Unit does Console`. The compiler then refuses everything else, which is good for a program that must never open a connection. An effect of your own needs a handler before it reaches `main` in both cases.

To look at a value while you find a mistake, put `echo` around it. It shows the place, the code, and the value on the error output, and gives the value back:

```ml
fn average(prices: Array[i32]) -> i32 {
  echo(prices.fold(0, fn(sum, price) sum + price)) / 3
}
```

```text
src/main.ast:2: prices.fold(0, fn(sum, price) sum + price) = 36
```

`echo` is no effect, so it works in every function without a change of its type. `todo()` stands for code that you still have to write, whatever its type is, and stops the program there. Both get a warning, and `asterion build` and `asterion publish` refuse them.

## 4. Failure
Failure is an effect too. It is called `Fail`:

```ml
fn check(order: Order) -> Order does Fail[Problem] {
  if order.total == 0 { Fail.raise(Empty) }
  order
}
```

`Fail.raise` does not come back. The handler for `Fail` does not call `resume`, so the rest of the function never runs.

To look at the failure yourself, write `try`. You get a `Result`, which is either `Ok` or `Err`:

```ml
match try check(order) {
  Ok(order) => ship(order)
  Err(Empty) => explain()
}
```

An operation of an effect can name one `Fail`, and no more: whoever handles it answers with a single `Result`. What can go wrong in several ways is one type with several variants.

Without `try`, the failure goes on to whoever called your function. Its type then has to say so, with `Fail[Problem]`. So you can see in the type that a function can fail, but not at each call inside it.

A `Result` is an ordinary value, so you can also store it or put it in a list. `?` turns it back into a `Fail`:

```ml
let order = result?   // the order, or Fail
```

Cleanup is written with `defer`. It runs when the block ends, also after a failure:

```ml
let file = open(path)
defer file.close()
```

A failure can also leave `main`, if its type has a text, its `Display`. The text is then written to the error output, and the program ends with exit code 1. This is how a command says that something went wrong; there is no function that ends the program:

```ml
fn main() {
  let path = Env.args().first().or_fail("name a file, as in `asterion run report sales.csv`")
  print_line("reading ${path}")
}
```

What stands after the folder in `asterion run report sales.csv` are the arguments of the program, which `Env.args()` of `std/env` gives. A program with options reads them into a record instead ([A Program for the Command Line](#a-program-for-the-command-line)), and can end with an exit code of its own.

A bug in the program, such as dividing by zero, is not a failure but a **panic**. It ends the program with exit code 101 and cannot be caught. The functions in [Functions that cannot stop the program](5-safe.md) give `None` or `Err` instead of a panic when a value comes from outside.

The message says how the program got there: the calls that have not ended, the innermost first, each with its line and its function. Functions of the standard library are left out, and calls that repeat are counted:

```text
panic: division by zero
  src/main.ast:6 in depth
  ... the same call 20 more times
  src/main.ast:21 in main
```

Only a test can expect a panic. `assert_panics` of `std/testing` runs a function that has to panic, and gives the message of the panic. The compiler refuses it anywhere else, so a program still cannot catch one:

```ml
import std/testing with assert_panics

test "an index outside of the array stops the program" {
  let items = [1, 2, 3]
  assert(assert_panics { items[9] }.contains("no element at position 9"))
}
```

## 5. The Standard Library
Common tasks are functions in the standard library. Call them on a value, such as `items.map(...)`.

`Option` and `Result` hold a value that may be missing or may be an error. `map` changes the value, `and_then` goes on to the next step, and `unwrap_or` gives a default. `ok_or` makes a `Result`, and `or_fail` gives the value or fails:

```ml
fn half(n: i32) -> Result[i32, String] { if n % 2 == 0 { Ok(n / 2) } else { Err("odd") } }
let some: Option[i32] = Some(8)
some.map(fn(n) n + 1).unwrap_or(0)  // 9
some.and_then(fn(n) if n > 0 { Some(n) } else { None })  // Some(8)
let none: Option[i32] = None
none.unwrap_or(0)   // 0
none.ok_or("missing")   // Err("missing")
let good: Result[i32, String] = Ok(8)
good.map(fn(n) n * 2).unwrap_or(0)   // 16
good.and_then(half)   // Ok(4)
fn need(value: Option[i32]) -> i32 does Fail[String] { value.or_fail("missing") }
fn need_result(result: Result[i32, String]) -> i32 does Fail[String] { result.or_fail() }
```

Arrays and lists have the same functions, and each gives its kind back:

```ml
let items = [3, 1, 2]
items.map(fn(n) n * 2)   // [6, 2, 4]
items.filter(fn(n) n > 1)   // [3, 2]
items.find(fn(n) n > 1)   // Some(3)
items.any(fn(n) n == 2)   // true
items.sort()   // [1, 2, 3]
items.sort_by(fn(a, b) Ord.compare(b, a))   // [3, 2, 1]
items.zip(["a", "b"])   // [(3, "a"), (1, "b")]
items.enumerate()   // [(0, 3), (1, 1), (2, 2)]
items.take(2)   // [3, 1]
items.chunks(2)   // [[3, 1], [2]]
items.group_by(fn(n) n % 2).get(1)   // Some([3, 1])
Array.repeat(0, 3)   // [0, 0, 0]
let list: List[i32] = [3, 1, 2]
list.map(fn(n) n * 2)   // [6, 2, 4]
```

A range has some of them too. `reverse` and `step_by` give a range again, so a loop over the result makes no array:

```ml
(1..=3).map(fn(n) n * n)   // [1, 4, 9]
(0..10).step_by(4).to_array()   // [0, 4, 8]
(0..3).reverse().to_array()   // [2, 1, 0]
```

```ml
fn numbers(count: i32) -> Array[i32] {
  let mut items: Array[i32] = []
  for number in 0..count { items = items.push(number) }
  items
}
```

An index or a slice that comes from outside can be outside the array: `get`, `checked_set`, and `checked_slice` give `None` instead of stopping the program; see [Functions that cannot stop the program](5-safe.md).

Assigning a new array to the same `mut` variable, as in `items = items.push(x)` or `items[i] = x`, is fast in a loop: while only that variable can reach the array, it is changed **in place** instead of copied. The same holds for an array in a field of a record in a `mut` variable, such as `state.items = state.items.push(x)`, and for an array that a handler collects into. It copies when the old array can still be seen, such as after `let copy = items`, after passing it to a function that keeps it or returning it, or when it is put in a variant or another array. A change also copies when the code that computes it can change the variable: in a handler, an operation, `resume`, or a call with effects; in a closure, any call. The first change after the array comes from elsewhere makes one copy.

`fn(n) n * 2` is a closure: a function without a name. When the last argument is a closure without parameters, its block can follow the call instead. `f(a) { ... }` means `f(a, fn() { ... })`, and without other arguments the parentheses go away. The block is still a closure: its last line is its value, and `return` cannot leave it. What a closure does counts for the function that runs it, so a closure never says its effects, also not when it says its result, as in `fn(id: i32) -> Order { Store.load(id) }`.

```ml
let missing: Option[i32] = None
missing.unwrap_or_else(fn() { 6 * 7 })   // 42
missing.unwrap_or_else { 6 * 7 }   // the same
```

Functions that each take a block, such as handlers, nest one inside the other, and the code drifts to the right. `with` at the start of a statement passes the rest of the block to a call instead, as the block after it: `with f(a)` followed by more lines means `f(a) { more lines }`. Names before `=` are the parameters of that block, so `with scope = async.scope` means `async.scope(fn(scope) { ... })`. It is only a way of writing: the two forms mean the same, and the rest still cannot `return` from the function around it. A `with` needs lines after it in its block. This is `main` of `examples/notes_api`:

```ml
fn main() {
  with storage.file_notes(folder)
  with routes.counting_requests
  with scope = async.scope
  let changes: Publisher[Versioned[Change]] = scope.publisher()
  with routes.publishing(changes)
  http.serve(address(), [route.all(answer)])
}
```

`Map` keeps values by key, and `Set` keeps different values in order:

```ml
let scores = Map.from_array([("Ada", 10), ("Ben", 20)])
scores.get_or("Ada", 0)   // 10
scores.get_or("Cleo", 0)   // 0
scores.merge(Map.from_array([("Ben", 30)])).get_or("Ben", 0)   // 30
Set.from_array([2, 1, 2]).union(Set.from_array([3])).to_array()   // [1, 2, 3]
```

Text has functions too:

```ml
"  Ada  ".trim()   // "Ada"
"Ada".to_upper()   // "ADA"
"Ada".strip_prefix("A")   // Some("da")
"7".pad_start(3, '0')   // "007"
"a,b,c".split(",")   // ["a", "b", "c"]
" to  be ".words()   // ["to", "be"]
```

Numbers have functions too:

```ml
3.max(4)   // 4
2.5.with_places(2)   // "2.50"
i32.min(3, 4)   // 3
(-3).abs()   // 3
2.pow(10)   // 1024
2.5.clamp(0.0, 1.0)   // 1.0
```

A divisor or a result that comes from outside can be zero or too large: the `checked_*` functions, such as `checked_div` and `checked_add`, give `None` instead of stopping the program; see [Functions that cannot stop the program](5-safe.md).

Every function that the standard library has is in [`4-library.md`](4-library.md).

### Patterns for Text
`std/regex` finds, takes apart, and changes text with regular expressions. The name before the quotes in `regex"..."` is a **tag**: it gets the text and the values in it apart from each other. The compiler checks the pattern:

```ml
import std/regex

fn years(text: String) -> Array[String] {
  regex"\b\d{4}\b".find_all(text).map(fn(found) found.text)
}

fn without_prices(text: String) -> String {
  regex"\\$\d+(\.\d\d)?".replace(text, fn(_) "[price]")
}
```

A backslash in the text of a tag needs no second one, unless it begins an escape of the language: `\\`, `\n`, `\r`, `\t`, `\"`, `\$`, or `\u{...}`. So a dollar sign is `\\$` in a pattern, because `\$` is only `$`, the end of the text. In an ordinary string, as in `regex.compile("\\d+")`, each backslash is written twice.

### A Program for the Command Line
`std/args` reads the arguments of a program into a record. The type of a field says how it is read, and the comment above it is its help:

```ml
import std/args with Program
import std/console with StandardError
import std/env with Env

/// Shrinks pictures.
type Options = {
  /// Says what it does.
  verbose: Bool,
  /// The longest side in pixels.
  size: u32,
  /// Where to write them, instead of beside the old ones.
  folder: Option[String],
  /// The pictures.
  pictures: Array[String],
} deriving (Arguments)

fn program() -> Program {
  args.program("shrink").short("verbose", 'v').default("size", "800").positional("pictures")
}

fn main() -> ExitCode does Env, Console, StandardError {
  with options: Options = args.run(program())
  for picture in options.pictures { print_line("${picture} to ${options.size}") }
  exit_code(if options.pictures.is_empty() { 1 } else { 0 })
}
```

`shrink -v --size=400 a.png b.png` runs the code after `with`. `shrink --help` writes the help, and `shrink --sise 400` ends with the exit code 2 after one message:

```text
error: there is no option `--sise`: did you mean `--size`?
`shrink --help` shows what can be given
```

A sum type is a list of commands, as in `notes add` and `notes list`: each variant holds the record of its own options. A sum type whose variants hold nothing is a choice, as in `--color never`. A test needs no arguments of the system, because `args.parse(program(), ["-v", "a.png"])` is a function without effects that gives a `Result`.

`std/path` puts paths together and takes them apart, and `std/files` works with whole files and folders:

```ml
for entry in files.walk("notes") {
  if path.extension(entry.path) == Some("md") { print_line(files.read_text(entry.path)) }
}
files.save_text("report.txt", report)   // the whole old file or the whole new one, also after a crash
files.save_text("token.txt", token, private: true)   // only its user can read it
files.with_temporary_folder(fn(folder) {
  files.copy("report.txt", path.join(folder, "copy.txt"))
})   // the folder is gone, also after a failure
```

What `files.walk` and temporary folders need is the effect `FileSystem`, which only native programs have.

A program can carry files inside itself, so that it is one file to install. `packed.text("schema.sql")` of `std/packed` is the content of `src/schema.sql` at the time when the program was built, and a file that is missing is an error then:

```ml
import std/packed

let schema: String = packed.text("schema.sql")
let logo: Array[u8] = packed.bytes("logo.png")
```

`examples/log_report` uses all of this, and `examples/word_count` is a small one with options.

### Other Programs
`std/process` runs other programs. A command is a program and a list of arguments, and `process.output` gives what it writes:

```ml
import std/process with ProcessError, Processes

fn branch(folder: String) -> String does Processes, Fail[ProcessError] {
  let git = process.command("git", ["branch", "--show-current"])
  process.output({ git with folder: Some(folder) }).trim()
}
```

No shell reads the arguments, so a name such as `a; rm -rf b` is only a strange name. A program that is not there, or that ends with another exit code than 0, is a `ProcessError`, whose text has what the program wrote to its error output. `Processes.run` gives every exit code as a result instead. The other fields of a command are its environment variables, its input, limits for the time and the size of its output, and `Shown` for an output that goes to the terminal.

`process.started` runs a program while the code goes on, to talk with it:

```ml
process.started(process.command("bc", []), fn(calculator) {
  calculator.write_text("6 * 7\n")
  print_line(Processes.read_line(calculator, Output).unwrap_or("nothing"))   // 42
})   // the program is gone, also after a failure
```

A program that was started never stays behind. When the block ends, its task is cancelled, or the whole program ends, it is asked to stop, with everything that it started itself, and is ended after 5 seconds if it does not. A block given to `started` cannot pass the program to other tasks. For that, use `Processes.start` and `defer Processes.stop(program)`.

In a test, `process.answered` answers in the place of the programs. `examples/repositories` asks `git`, and has such a test.

## 6. Waiting and Tasks
Waiting is an effect too, called `Async`. A function that waits says so in its type, like every other effect:

```ml
import std/async with Async
import std/clock with Duration

fn main() {
  Async.sleep(Duration.millis(500))
}
```

`Duration` is shown as text, such as `250ms`, `1.5s`, `1m 30s`, `2h 5m`, or `3d 4h`. A `Time` is shown in UTC as ISO 8601 with milliseconds, and `Time.parse` reads that text:

```ml
import std/clock with Duration, Time

fn main() {
  let at = Time.parse("2026-12-18T19:31:52.004Z")
  print_line("${Duration.millis(90000)} ${at}")
}
```

`time.plus(duration)` and `time.minus(duration)` go forward and back, `later.since(earlier)` is the time between two moments, and durations have `+`, `-`, and `times`. So the start of the last seven days is `Clock.now().minus(Duration.days(7))`. A length of time is never negative: `Duration.days(-7)` stops the program and says so.

The clock of the machine can be set, also backwards. To measure, take the difference of two calls of `Clock.elapsed_nanos()`, which counts nanoseconds and never goes back:

```ml
let start = Clock.elapsed_nanos()
let found = search(board)
print_line("${(Clock.elapsed_nanos() - start) / 1000} microseconds")
```

`clock.at(time)` stops the clock for a test, as in `clock.at(Time.parse("2026-12-24T12:00:00Z")) { greeting() }`.

Tasks run while other code goes on. `async.scope` gives you a place to start them. `spawn` starts a task and gives a `Task`; `wait` waits for the task and gives its result. Two pages load at once here, so it takes about 50 ms instead of 100 ms. `start` is `spawn` for a task whose result nobody needs:

```ml
import std/async with Async

effect Pages {
  fn load(name: String) -> String
}

fn fetch_two() -> String does Pages, Async {
  async.scope(fn(s) {
    let first = s.spawn { Pages.load("intro") }
    let second = s.spawn { Pages.load("guide") }
    "${first.wait()} ${second.wait()}"
  })
}
```

A scope ends only when all of its tasks have ended. If a task fails and nothing inside it handles the failure, the other tasks of the scope are cancelled: their `defer` expressions run, and then the failure leaves `async.scope`.

Most programs need no scope of their own. `async.map` does something for each item, a few at the same time, and gives the results in the order of the items. `async.first` gives the result of whatever ends first, and cancels the rest:

```ml
let pages = async.map(addresses, fn(address) http.get(address), at_once: 8)
let answer = async.first([fn() ask("one.example"), fn() ask("two.example")])
```

`task.cancel()` stops one task and leaves the others of its scope alone.

`async.timeout(limit, body)` gives `Some(result)`, or cancels `body` and gives `None` when the time is up:

```ml
let pages = async.timeout(Duration.millis(100)) { fetch_two() }
```

A task cannot change a `mut` variable from outside; copy the value before you start the task. Tasks share values by returning them, which `wait` gives back. The compiler reports this attempt:

```ml
fn fail_to_add() -> Unit does Async {
  let mut total = 0
  async.scope(fn(s) {
    s.start {
      total += 1
    }
  })
}
```

```text
error[EFF-31]: the block after the call shares the variable `total`, so it cannot run as a task
  = note: to use the value that `total` has now, copy it first, as in `let now = total`
```

Tasks can run at the same time, on different processor cores, as they do in machine code. In JavaScript they take turns, but a program must not rely on that: the compiler checks the same rules for both, so that a program that works in one works in the other.

The one place where tasks meet is a handler around their scope, because every task uses it. A clause of such a handler may keep a `mut` variable: the handler then deals with one operation at a time, as if the clause had a lock, until the clause calls `resume`, ends, or waits. The code under the `handle` must not use that variable while its tasks run; the `return` clause and the code after the `handle` can:

```ml
fn count_visits() -> i32 does Async {
  let mut count = 0
  handle async.scope(fn(s) {
    s.start { Counter.add(1) }
    s.start { Counter.add(1) }
    count
  }) {
    Counter.add(amount) => {
      count += amount
      resume(())
    }
  }
}
```

```text
error[EFF-33]: the code under this `handle` uses `count`, and a clause of the `handle` uses it; the code can run tasks, and the clause can run for one of them at the same time
  = note: use `count` after the `handle` or in its `return` clause, when the tasks have ended; to read it earlier, give the effect an operation whose clause gives its value
```

Another task can come between two operations, even when neither waits. To read and change the count together, write one operation that does both, such as `Counter.add(1)`, rather than `Counter.get()` and then `Counter.set(...)`.

Tasks can also share something outside the program, such as a file. Other tasks can run while a task waits, so two tasks that read it, wait, and then write it can undo each other's work. `async.lock()` makes a `Lock`, and `async.alone(lock) { ... }` runs the body when no other task runs code under that lock. Tasks get their turn in the order in which they came, and the lock is free again however the body ends: with a result, a failure, or cancellation. Calling `alone` with a lock inside its own body waits forever, so it is a panic.

```ml
import std/async with Async
import std/clock with Duration

fn main() {
  let lock = async.lock()
  async.scope(fn(s) {
    s.start {
      async.alone(lock) {
        print_line("first")
        Async.sleep(Duration.millis(10))
        print_line("first done")
      }
    }
    s.start { async.alone(lock) { print_line("second") } }
  })
}
```

A test has no effects, so it runs waiting code with `async.simulate`. No real time passes, and tasks take turns in a fixed order:

```ml
test "two pages" {
  let pages = async.simulate {
    handle fetch_two() {
      Pages.load(name) => {
        Async.sleep(Duration.millis(1000))
        resume("<h1>${name}</h1>")
      }
    }
  }
  assert(pages == "<h1>intro</h1> <h1>guide</h1>")
}
```

Code that waits and also looks at the clock runs with `async.simulate_at(start, body)`. `Clock.now()` is `start` at first, and goes on with everything that sleeps.

Tasks send each other values through a `Channel`. `s.channel(capacity)` makes one for the scope `s`, and `capacity` says how many values can wait in it. `send` waits while the channel is full, and `receive` waits while it is empty. `close` says that no more values come: `receive` then gives the values that are left, and then `None`, and `send` fails with `Closed`. `for` receives until then. The end of the scope closes the channel too. Here, one task makes numbers and another adds them:

```ml
import std/async with Async, Channel

fn total(count: i32) -> i32 does Async {
  async.scope(fn(s) {
    let numbers: Channel[i32] = s.channel(8)
    s.start {
      defer numbers.close()
      let _ = try for n in 1..=count { numbers.send(n) }
    }
    let mut sum = 0
    for n in numbers { sum += n }
    sum
  })
}
```

A value that is sent cannot be changed by anyone, so the sender and the receiver can both go on using it. A channel cannot carry a `local` value, or a closure that shares a `mut` variable. `examples/account_actor` is a task that owns a bank account and answers messages, each question with a channel for its answer.

If every task waits and nothing can wake one, such as a receiver whose channel nobody closes, the program stops with a panic that lists what each task waits for, and its calls:

```text
panic: the program cannot go on: every task waits, and nothing can wake one
  `main` waits to receive from channel 1
  src/main.ast:9 in a function in main
  src/main.ast:5 in main
```

## 7. The Network
A program asks a web server with the effect `Http`. `http.get` sends a request and gives the response:

```ml
import std/http with Http, HttpError

fn title(url: String) -> String does Http, Fail[HttpError] {
  let response = http.get(url)
  if response.is_ok() { response.text() } else { "no title (${response.status})" }
}

title("http://127.0.0.1:8000/books/1")   // "Dune"
title("http://127.0.0.1:8000/books/2")   // "no title (404)"
title("http://127.0.0.1:9999/books/1")   // fails: `http://127.0.0.1:9999/books/1`: connect ECONNREFUSED 127.0.0.1:9999
```

A server that says 404 has still answered, so this is not a failure. `is_ok` says whether the status is from 200 to 299, and `text` reads the body as text. `http.get` fails with an `HttpError` when the request fails or the answer is not whole.

A request waits, so several can run at once, with the tools of part 6. This asks for all pages at once, and gives `None` if they take longer than two seconds:

```ml
fn load_all(urls: Array[String]) -> Option[Array[Response]] does Http, Async, Fail[HttpError] {
  async.timeout(Duration.seconds(2)) {
    async.scope(fn(s) {
      let tasks = urls.map(fn(url) s.spawn { http.get(url) })
      tasks.map(fn(task) task.wait())
    })
  }
}
```

Most programs ask one server many times. A client keeps its address, its headers, and a time limit, and reads and writes JSON:

```ml
import std/http/client

type Book = { id: i64, title: String } deriving (Codec)
type NewBook = { title: String } deriving (Codec)

fn rename(id: i64, title: String) -> Book does Http, Async, Fail[HttpError] {
  let shop = client.at("https://shop.example.com/api").with_bearer("the token")
  shop.put("/books/${id}", NewBook { title })
}
```

Here a status such as 404 is a failure: `Unexpected`, which has the whole answer. A text from outside belongs into an address with `url.path(["books", title])` of `std/http/url`, which escapes it.

A web server is an array of **routes**. Each says which requests a function answers. `http.serve` finds the route for a request and runs its function in a task of its own, so a slow request does not hold up the others:

```ml
import std/async with Async
import std/http with HttpError, HttpServer, Refusal, Request, Response, Route
import std/http/route

type Order = { id: i64, item: String } deriving (Eq, Debug, Codec)
type NewOrder = { item: String, count: i32 } deriving (Codec)

effect Orders {
  fn find(id: i64) -> Option[Order]
  fn place(order: NewOrder) -> Order
}

fn find(request: Request) -> Response does Orders, Fail[Refusal] {
  let id: i64 = request.part("id")
  http.json(200, Orders.find(id).or_fail(http.refusal(404, "there is no order ${id}")))
}

fn place(request: Request) -> Response does Orders, Fail[Refusal] {
  let order: NewOrder = request.read_json()
  http.json(201, Orders.place(order))
}

fn routes() -> Array[Route[Orders]] {
  [route.get("/orders/:id", find), route.post("/orders", place)]
}
```

`:id` is a part of the path, and `request.part("id")` reads it as the type that the program asks for. `read_json`, `read_query`, `read_form`, and `read_headers` read a record, and `deriving (Decode)` is all that its type needs. What does not fit never reaches the rest of the function. The answer then names every mistake:

```sh
curl -s http://127.0.0.1:8080/orders -H 'content-type: application/json' -d '{"count":"two"}'
# {"title":"Unprocessable Content","status":422,"detail":"the body does not fit","mistakes":[
#   {"at":["item"],"problem":"the field `item` is missing"},
#   {"at":["count"],"problem":"expected a whole number, found a string"}]}
```

A `Refusal` is a failure that becomes an answer. `http.refuse(409, "it is sold")` ends the function with one, `or_fail` takes one for an `Option`, and `?` for a `Result`. Any other failure gives status 500, its text goes to the error output and not to whoever asked, and the server goes on. 404, 405, `HEAD`, and `OPTIONS` need no code.

A test asks the routes without a server, and code that asks servers is tested against routes with `http.answered`:

```ml
test "an order is found, or there is none" {
  let ask = fn(path) {
    handle http.answer(routes(), http.request(Get, path)) {
      Orders.find(id) => resume(if id == 7 { Some(Order { id, item: "tea" }) } else { None })
      Orders.place(new) => resume(Order { id: 8, item: new.item })
    }
  }
  assert(ask("/orders/7").text() == "{\"id\":\"7\",\"item\":\"tea\"}")
  assert(ask("/orders/8").status == 404 && ask("/orders/x").status == 404)
}

test "a missing book has no title" {
  let found = http.answered(fn(_) http.empty(404)) { try title("https://example.com/books/2") }
  assert(found == Ok("no title (404)"))
}
```

`route.around` puts a function around routes. `next()` is the answer of the route inside. The function can also answer an effect of the routes, which is how they learn who asks: a route that performs `Session` does not fit anywhere else. `route.around_all` is also around 404 and 405, as a log should be:

```ml
import std/http/around

effect Session { fn name() -> String }

fn mine() -> Array[Route[Session]] {
  [route.get("/me", fn(_) http.response(200, "you are ${Session.name()}"))]
}

fn service() -> Array[Route[()]] {
  let signed_in = mine() |> route.around(fn(request, next) {
    let name = request.cookie("session").or_fail(around.signed_out())
    handle next() { Session.name() => resume(name) }
  })
  signed_in |> route.around_all(fn(request, next) {
    with around.safe_headers
    with around.cors(request, around.for_pages_of(["https://shop.example.com"]))
    next()
  })
}
```

A real program does not do this by hand: `std/session` and `std/oauth` say who asks, as *Signing In* below shows. `log.request`, `metrics.request`, and `trace.request` go around routes in the same way, and `around.within` is a time limit. `with around.packed(request)` sends text in fewer bytes to clients that can read them, and leaves out answers whose length could tell a secret to another site. `http.new_cookie` makes a cookie that scripts and other sites cannot use, and `with_cookie` puts it into an answer. `route.group("/api", routes)` has a path in front, and `route.files("/", folder)` answers with files.

What a server remembers between requests comes from an effect. Its handler is around `serve`, so every request asks the same handler. The answers here are `visit 1`, `visit 2`, and so on. A test gives the routes its own handler of `Visits`, and a real program could give one that uses a database. `examples/web_server` is a whole server like this, with its tests:

```ml
effect Visits { fn next() -> i32 }

fn visits() -> Array[Route[Visits]] {
  [route.get("/", fn(_) http.response(200, "visit ${Visits.next()}"))]
}

fn main() {
  let mut visits = 0
  handle http.serve("127.0.0.1:8080", visits()) {
    Visits.next() => {
      visits += 1
      resume(visits)
    }
  }
}
```

A body can also go in parts, with the effect `HttpParts`, so a large file or a long answer is never in memory at once. `http.response_stream` sends the status and headers at once, and then the body as the function writes it. Each write waits until the client can take more, so a client that reads slowly slows the writer down. `std/http/events` sends events this way, which a page reads with `EventSource`. This sends one each second until the client goes away, which cancels the task of the request:

```ml
import std/http/events

fn ticks(_request: Request) -> Response does Async, HttpParts, Fail[HttpError] {
  let mut second = 0
  events.response(fn(send) {
    while true {
      send(events.json(second))
      Async.sleep(Duration.seconds(1))
      second += 1
    }
  })
}
```

A body of a request has at most 2 MiB, and `route.post("/orders", place).at_most(bytes)` sets another limit. With `in_parts`, the function reads it itself, with `http.reading`, or a form with files with `http.each_part`. Limits say how much of a form it takes, and the name of a file has no folders in it:

```ml
import std/http/form

fn upload(request: Request) -> Response does HttpParts, Fail[HttpError], Fail[Refusal] {
  let mut sizes: Array[String] = []
  http.each_part(request, form.limits(), fn(part, next) {
    let mut size = 0
    let mut bytes = next()
    while !bytes.is_empty() {
      size += bytes.len()
      bytes = next()
    }
    sizes = sizes.push("${part.file.unwrap_or(part.name)}: ${size}")
  })
  http.json(200, sizes)
}

let photos: Route[HttpParts] = route.post("/photos", upload).in_parts()
```

On a **web socket**, both sides send messages whenever they want. `socket.accept` of `std/http/socket` answers a route with one, and `socket.connect` is the client. Pages of other sites are refused, because a browser would send the cookies of the person:

```ml
import std/http/socket

fn echo(request: Request) -> Response does HttpParts, Async, Fail[Refusal] {
  socket.accept(request, socket.settings(), fn(chat) {
    while let Some(message) = chat.next() { chat.send(message) }
  })
}
```

`examples/web_server` sends files and events, and `examples/url_shortener` and `examples/orders_database` are services with JSON.

`Net` is lower: a connection that carries bytes from one program to another, without HTTP. `net.serve` calls a function with each connection in a task of its own, `net.read_line` and `net.write_text` read and write lines, and `Net.close` ends the connection. A program should close what it opens, with `defer`. If it forgets, a file, a connection, or a server is closed when nothing refers to it anymore. `Net.connect_tls` opens an encrypted connection to a server, whose certificate is checked. `examples/echo_server` sends back every line it gets, and tests this with an own handler of `Net`.

A server can also speak TLS itself, for `https` URLs, with the effect `HttpSetup`, which listens with settings. It needs two PEM files: the certificate of the server, with those that lead from it to a root, and its private key. `http.serve_with` reads them before it listens, and fails with `NoAnswer` if one cannot be read or the key does not belong to the certificate. It looks at the files again while it runs, so a new certificate needs no restart. Each client chooses HTTP/2 or HTTP/1.1, and the routes are the same as for `serve`:

```ml
fn main() {
  let keys = TlsKeys { certificate: "server.pem", key: "server-key.pem" }
  let hello = route.get("/", fn(_) http.response(200, "hello over TLS"))
  http.serve_with("127.0.0.1:8443", http.settings().with_keys(keys), [hello])
}
```

A server can also ask its clients for certificates, so that it knows which program calls it. The setting `clients` of `Tls` is `Required` or `Optional`, with the PEM file of the root that the certificates must lead to, and `http.client_name(request)` gives the name in the certificate:

```ml
fn main() {
  let keys = TlsKeys { certificate: "server.pem", key: "server-key.pem" }
  let tls = Tls { keys, clients: Required("clients.pem") }
  let hello = route.get("/", fn(request) {
    http.response(200, "hello ${http.client_name(request).unwrap_or("nobody")}")
  })
  http.serve_with("127.0.0.1:8443", { http.settings() with tls: Some(tls) }, [hello])
}
```

A client presents its certificate with `http.with_certificate(keys, fn() http.get(url))`, which has the effect `HttpsClient`.

A server has at most 10000 connections open at once, and more wait until one closes. `http.serve_with(address, { http.settings() with connections: 500 }, routes)` has at most 500. A connection on which no request was open for 5 seconds is closed, and so is one whose client sends nothing of a body for 10 seconds while the server waits for it.

A page can ask servers, but cannot be one, and cannot send a body in parts, because `fetch` in a browser cannot do that everywhere. So naming `HttpServer` or `HttpParts` in a package for the browser is an error (part 11).

### A Database
`std/database` asks a database in SQL. Code performs the effect `Database`, and `main` decides which one it is. `postgres.connect` connects it to a Postgres server:

```ml
import std/env with Env
import std/database with Database, DatabaseError, sql
import std/postgres

type Order = { id: i64, customer: String, note: Option[String] } deriving (FromRow)

fn orders_of(customer: String) -> Array[Order] does Database, Fail[DatabaseError] {
  database.query(sql"select id, customer, note from orders where customer = ${customer}")
}

fn move_order(id: i64, customer: String) -> Unit does Database, Fail[DatabaseError] {
  database.transaction {
    let changed = database.affected_rows(sql"update orders set customer = ${customer} where id = ${id}")
    if changed == 0 { Fail.raise(DatabaseError.NoRow) }
    database.execute(sql"insert into moves (order_id) values (${id})")
  }
}

fn main() {
  with postgres.connect(Env.var("DATABASE_URL"))
  move_order(7, "Ada")
  Console.print_line("${orders_of("Ada").len()} orders")
}
```

A value in a `${}` goes to the server apart from the text, so no input can change what a statement does. A query in a `${}` becomes a piece of the new one, which is how conditions are put together. `deriving (FromRow)` reads each field from the column with its name, and a column that is missing or has another type is a failure that names it. The changes of a `transaction` are kept together at its end, or taken back if it fails or is cancelled. A broken rule of a table comes back as `Violated` with the name of the constraint.

The address looks like `postgres://user:password@host:5432/name`. The connection uses TLS unless the address ends with `?sslmode=disable`, which is for a server on the same machine. `examples/orders_database` is a web service with all of this and with migrations, which `database.migrate` applies once.

With `std/sqlite`, the same code asks a database that is a file and a part of the program, so there is no server to run. A small tool or service needs nothing else:

```ml
import std/database with Database, DatabaseError, Migration, sql
import std/sqlite

fn tables() -> Array[Migration] {
  let notes = sql"create table notes (id integer primary key, title text not null unique)"
  [Migration { name: "notes", statements: [notes] }]
}

fn titles() -> Array[String] does Database, Fail[DatabaseError] {
  database.column_of(sql"select title from notes order by title")
}

fn main() {
  with sqlite.connect("notes.db")
  let _ = database.migrate(tables())
  database.execute(sql"insert into notes (title) values (${"tea"}) on conflict do nothing")
  Console.print_line(titles().debug())
}
```

SQLite has only five types, `integer`, `real`, `text`, `blob`, and `any`. The columns of a table take nothing else than what they say, a `Bool` is stored as 0 or 1, and a `Time`, a `Decimal`, a `Uuid`, `Json`, and an array as text, and they are read back as they were.

A test needs neither a server nor a file. `with sqlite.in_memory` gives it a new database that runs real SQL, and `database.answered` handles `Database` with a function that gives the rows for each query. `examples/notes_database` is a web service that is tested this way.

`std/dynamo` asks DynamoDB, the database of AWS, in the same way. Code performs the effect `Dynamo`, and `dynamo.connect` connects it:

```ml
import std/dynamo with Dynamo, DynamoError, expr, key

type Link = { code: String, url: String, visits: i64, note: Option[String] }
  deriving (ToAttribute, FromAttribute)

fn keep(link: Link) -> Unit does Dynamo, Fail[DynamoError] {
  dynamo.write(dynamo.put("links", link).only_if(expr"attribute_not_exists(code)"))
}

fn visit(code: String) -> Option[Link] does Dynamo, Fail[DynamoError] {
  dynamo.write_and_get(dynamo.update("links", key("code", code), expr"add visits ${1}"))
}

fn popular() -> Array[Link] does Dynamo, Fail[DynamoError] {
  dynamo.all({ dynamo.scan("links") with filter: Some(expr"visits > ${100}") })
}

fn main() {
  with dynamo.connect(dynamo.options_from_env())
  keep(Link { code: "tea", url: "https://example.com", visits: 0, note: None })
  Console.print_line("${visit("tea").is_some()} ${popular().len()}")
}
```

In `expr`, every word that is not a keyword or a function is the name of an attribute, and names and values go to the server apart from the text. `put`, `update`, and `delete` only make a write: `dynamo.write` does it, and `dynamo.transact_write` does several together or none. A condition that is not true is the failure `ConditionFailed`. A search is read with `page`, which also gives the search for the next page, with `each`, or with `all`. Requests that DynamoDB did not take are sent again for up to 15 seconds.

`options_from_env` takes the region from `AWS_REGION` and the keys from `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY`, or from the container or the virtual machine that the program runs in. `AWS_ENDPOINT_URL_DYNAMODB` is the address of a DynamoDB for tests. A test needs none: `dynamo.answered` handles `Dynamo` with a function. `examples/links_database` is a web service with all of this.
### What All Machines Know
`std/redis` keeps values in Redis or Valkey, a server that all machines of a service can ask: who is signed in, what was looked up a moment ago, what is waiting to be done. Code performs the effect `Redis`, and `redis.connect` connects it:

```ml
import std/clock with Duration
import std/env with Env
import std/redis with Redis, RedisError, cmd
import std/redis/scores

type Visitor = { name: String, visits: i64 } deriving (Codec)

fn welcome(session: String, name: String) -> i64 does Redis, Fail[RedisError] {
  let visits = redis.increase("visits:${name}")
  redis.set("session:${session}", Visitor { name, visits }, ends: After(Duration.seconds(1800)))
  let _ = scores.set("most_visits", name, visits.round_to_f64())
  visits
}

fn main() {
  with redis.connect(Env.var("REDIS_URL"))
  Console.print_line("visit ${welcome("a1", "Ada")}")
  let visitor: Option[Visitor] = redis.get("session:a1")
  let best: Array[(String, f64)] = scores.top("most_visits", 3)
  let length: i64 = redis.ask(cmd"strlen ${"session:a1"}")
  Console.print_line("${visitor.is_some()} ${best.len()} ${length > 0}")
}
```

A value is stored as text, as digits, or as JSON, and `ends` says when it is gone by itself. `redis.cached(key, ends) { ... }` gives the value of a key, or makes it once and keeps it. Lists, sets, hashes, and scores have modules of their own below `std/redis`, and `cmd` writes every other command: each `${}` is one part of it, whatever is in it. `redis.transaction` runs several with nothing in between.

`redis.publish` tells something to everybody who runs `redis.listen` at the moment. What must not be lost goes into a stream: `streams.consume` shares out its entries among the members of a group, and one that nobody was done with comes again. `locks.alone` runs code that only one program at a time may run.

The address looks like `rediss://user:password@host:6379/0`. With `redis://`, the connection is not encrypted, which is for a server on the same machine. A test needs no server: `with memory.keep` of `std/redis/memory` handles `Redis`, and in `async.simulate_at` its values end with the time that the code sleeps. `examples/orders_database` is tested this way. It keeps its sessions in Redis with `std/redis/sessions`.

### Files in an Object Storage
A service that runs on several machines keeps the files of its users in an object storage: a server where each file has a key. `std/objects` works with every server that speaks the protocol of S3, rented or your own. Code performs the effect `Objects`, and `server.keep` connects it:

```ml
import std/clock with Duration
import std/objects with ObjectError, Objects, about
import std/objects/server

fn keep_letter(name: String, letter: String) -> Unit does Objects, Fail[ObjectError] {
  objects.put("letters/${name}", letter.to_bytes(), about("text/plain"), only: IfAbsent)
}

fn main() {
  with server.keep(server.options_from_env())
  keep_letter("tea.txt", "Dear Ada")
  print_line(objects.get("letters/tea.txt").text())
  objects.each(objects.search("letters/"), fn(item) print_line("${item.key}: ${item.size}"))
  print_line(objects.download_link("letters/tea.txt", Duration.seconds(600)))
}
```

`options_from_env` reads the address of the server, the bucket, and the keys from `OBJECTS_ADDRESS`, `OBJECTS_BUCKET`, `OBJECTS_KEY`, and `OBJECTS_SECRET`. With `only: IfAbsent`, `put` fails if the key is taken, and with `only: IfVersion(version)` if somebody else wrote the object since it was read.

`put_parts` writes a file that is larger than the memory, as in `with write = objects.put_parts(key, about("video/mp4"))`, and `get_parts` reads one. If the code that writes fails or is stopped, nothing is left of the file.

`download_link` gives a URL with which anyone can read one object for some time, and `upload_link` a request with which a browser writes one, so that large files do not pass through the service. `examples/photo_album` does that.

A test runs the same code with `with memory.keep` of `std/objects/memory`, without a server. During development, `with folder.keep("data")` of `std/objects/folder` keeps the objects as files. Only the native target has these modules.

### Messages
`std/kafka` sends messages to Kafka and reads them. Code performs the effect `Messages`, and `kafka.connect` connects it to servers:

```ml
import std/env with Env
import std/kafka with KafkaError, Messages, Received

type Placed = { id: i64, customer: String } deriving (Codec)

fn place(order: Placed) -> Unit does Messages, Fail[KafkaError] {
  let _ = kafka.send(kafka.json("orders", order).with_key(order.customer))
}

fn bill(received: Received) -> Unit does Messages, Console, Fail[KafkaError] {
  let read: Result[Placed, KafkaError] = try received.decode()
  match read {
    Ok(order) => Console.print_line("a bill for ${order.customer}")
    Err(_) => { let _ = kafka.send(received.forward("orders-unread")) }
  }
}

fn main() {
  with kafka.connect(Env.var("KAFKA_SERVERS"))
  place(Placed { id: 7, customer: "Ada" })
  kafka.consume(kafka.group("billing", ["orders"]), bill)
}
```

`kafka.send` waits until every replica keeps the message. Messages with the same key stay in order. `kafka.consume` makes the program a member of a group: programs with the same group share out the messages, each partition to one of them. Messages of different partitions are handled at the same time, and those of one partition one after the other.

A message is done only when the function returned for it. If the program crashes before that, or the function fails, the message comes again, to this program or to another one of the group. So nothing is lost, but a message can come twice, and the function has to be safe to repeat, for example by keeping the number of an order that it handled. What becomes of a message that cannot be read or handled stands in the function: `bill` sends it to a topic of its own. A failure that the function lets go on ends `consume`.

The servers look like `one.example.com:9093,two.example.com:9093`. The connection uses TLS unless `plaintext://` stands in front, which is for a server on the same machine. `kafka.connect_with` takes a user and a password as well. The runtime library for Kafka is built with `just runtime-kafka`. A test needs no server: `kafka.in_memory` keeps the topics in memory and gives back what was sent. `examples/orders_events` is a web service that writes events, and `examples/orders_billing` reads them.

### gRPC and Protocol Buffers
Services in all languages call each other with gRPC. A `.proto` file says what one can ask of a service, and `asterion proto` makes a module from each one in the folder `proto` of a package. This is a part of `proto/parcels.proto` of `examples/parcels`:

```proto
message Parcel {
  string to = 1;
  int32 weight = 2;
}

service Parcels {
  rpc Send(Parcel) returns (Receipt);
  rpc Track(TrackRequest) returns (stream Step);
}
```

`src/parcels.ast` then has a record for each message and an effect for the service. The caller performs the effect, and `parcels_at` sends it to a server:

```ml
import parcels with Parcel, Parcels, TrackRequest
import std/async with Async
import std/grpc with Status
import std/proto

fn send(to: String, weight: i32) -> Unit does Parcels, Async, Console, Fail[Status] {
  let receipt = Parcels.send({ Parcel.empty() with to: to, weight: weight })
  let steps = Parcels.track({ TrackRequest.empty() with id: receipt.id })
  while let Some(step) = steps.next() { print_line(step.kind.debug()) }
}

fn main() {
  with parcels.parcels_at(grpc.target("https://parcels.example.com:443"))
  send("Lund", 500)
}
```

`Parcel.empty()` is a message without anything in it. Filling it with `with` keeps working when the file gets another field. A message in a field, and a field with `optional`, is an `Option`, a `oneof` is an `Option` of a sum type, and an `enum` has the variant `Other(number)` for numbers that a newer program sends.

The service handles the same effect. `carrying` is its handler, and `grpc.serve` runs it around each call:

```ml
fn carrying[T, E](body: fn() -> T does (Parcels, E)) -> T does Book, Async, E {
  with scope = async.scope
  handle body() {
    Parcels.send(parcel) => resume(try receipt(parcel))
    Parcels.track(request) => resume(Ok(grpc.stream(scope, fn(out) {
      for step in Book.steps(request.id) { out.send(step) }
    })))
  }
}

fn receipt(parcel: Parcel) -> Receipt does Book, Fail[Status] {
  if parcel.weight <= 0 { Fail.raise(grpc.status(InvalidArgument, "it weighs nothing")) }
  { Receipt.empty() with id: Book.add(parcel) }
}

fn main() {
  with in_memory
  let services = [parcels.parcels_service(carrying)] |> health.added() |> reflection.added()
  grpc.serve("0.0.0.0:50051", services)
}
```

A failure is a `Status` with a code such as `NotFound`, a text, and details for programs: `status.with_detail(message)` adds one, and `status.detail()` finds it. A call fails with `DeadlineExceeded` after 30 seconds, or after the time of `grpc.within(limit) { ... }` around it. The server hears how much time is left, and what it calls itself has no more. When a caller leaves, its code on the server is cancelled.

`health.added` tells whoever starts the server whether it works, and `reflection.added` tells tools such as `grpcurl` what it has. The code of a service reads what the caller sent besides the request with `grpc.header(name)`, which is the effect `Caller`. A test needs no server: it runs the code of the caller under `carrying`. `examples/parcels` has all of this.

Messages are also useful alone. `proto.encode(order)` gives bytes, `proto.decode(bytes)` reads them, and `std/proto/json` has the JSON that other languages expect.

### Dates and Time Zones
`std/date` has dates, which are days in a calendar and not moments, and `std/zone` says what the clocks of a place show at a moment, and at which moment they show something:

```ml
import std/clock with Clock, Time
import std/date with DateError, DateTime, TimeOfDay
import std/format with pattern
import std/zone with Zone

fn reminder(zone: local Zone) -> Time does Clock, Fail[DateError] {
  let today = zone.at(Clock.now()).date
  zone.time(DateTime { date: today.plus_months(1), time: TimeOfDay.of(9, 0, 0) })
}

fn main() {
  let stockholm = zone.named("Europe/Stockholm")
  let long = pattern"${WeekdayName}, ${DayNumber} ${MonthName} ${Year} at ${Hour}:${Minute}"
  print_line(long.format(reminder(stockholm), stockholm))
}
```

One month after the 31st of January is the last day of February. A time in the hour that the clocks jump over in spring becomes one hour later, and of the hour that they show twice in autumn, `time` takes the first one. A program that wants something else asks `times`, which gives all moments: none, one, or two. A pattern also reads text, as in `pattern"${Day}.${Month}.${Year}".parse_date("22.12.2026")`. The database of time zones is part of the program, so it needs no files of the system; a page uses the one of the browser. Keep the name of the zone with a date in the future, because countries change their clocks. `Clock` is the only way to the present time, so a test chooses which day it is. A date that is written in the program is `date"2026-12-24"` after `import std/date`; the compiler checks it, so it cannot fail as `Date.parse(text)` can.

### What a Service Says
`std/log` writes what a program does. Code performs the effect `Log`, so its type shows that it logs, and `main` decides where the entries go:

```ml
import std/log with Log

fn place(item: String, count: i32) -> Unit does Log {
  log.info("order placed", [log.field("item", item), log.field("count", count)])
}

fn main() {
  with log.to_standard_error(Info, ByTerminal)
  with log.with_fields([log.field("shop", "Lund")])
  place("tea", 2)
}
```

In a terminal, that is `2026-12-22T08:57:16.004Z INFO order placed shop=Lund item=tea count=2`. Anywhere else, it is a line of JSON with `time`, `level`, `message`, and `fields`. The levels are `log.detail`, `log.info`, `log.warning`, and `log.error`, and entries below the level that `main` names are left out. A field takes any value with `Encode`. What changes from entry to entry belongs into a field and not into the message, so that entries can be found. In a test, `log.collected` gives the entries as values.

A password that must never be seen has the type `Secret[String]`. A program that puts one into a field, into a text, or into JSON does not compile, and `log.reveal` gives the value where it is needed.

`std/metrics` counts and measures. A counter, a gauge, or a histogram is a value at the top of a file, with the names of its labels, and `metrics.page()` is the answer to Prometheus:

```ml
import std/http with Request, Response
import std/metrics with Counter, Metrics

let orders: Counter = metrics.counter("orders_total", "Orders placed.", ["item"])

fn answer(request: Request) -> Response does Metrics {
  if request.path() == "/metrics" { return metrics.page() }
  metrics.count(orders, ["tea"])
  http.response(201, "placed")
}
```

`std/trace` says which parts the work for a request has and how long each took: `with trace.span("ask the stock", [])` makes the rest of a block a span. `with trace.passed_on` lets the requests of the rest carry the trace on to other services. `trace.sent_to` in `main` sends all spans to an OpenTelemetry Collector or to Jaeger, and `trace.ignored` to nobody.

Each of the three has a function `request` for the code of one request. This service writes a line for each request, measures it, and has it as a span:

```ml
let service = orders() |> route.around_all(fn(request, next) {
  with log.request(request)
  with metrics.request(request)
  with trace.request(request)
  next()
})
http.serve("127.0.0.1:8084", service)
```

If the request has a `request-id`, all entries that its code writes have it too. A failure is answered with status 500, and its text is in the entry. `examples/orders_database` has all of this.

A native program also shows what it does right now. `kill -QUIT` with its number, or Ctrl-\\ in its terminal, writes to the standard error what each task waits for, for how long, and its calls, and the program goes on. `std/inspect` gives the same text to the program, and profiles of the processor and of the memory, as files that `go tool pprof` and speedscope open:

```ml
import std/clock with Duration
import std/http with Request, Response
import std/inspect with Inspect, InspectError

fn look(request: Request) -> Response does Inspect, Fail[InspectError] {
  match request.path() {
    "/inspect/processor" => file(Inspect.processor(Duration.seconds(10)))
    "/inspect/memory" => file(Inspect.memory())
    _ => http.response(200, Inspect.tasks())
  }
}

fn file(bytes: Array[u8]) -> Response { Response { status: 200, headers: [], body: bytes } }
```

These answers show the insides of the service, so the code before `look` has to make sure that only you can ask for them. `inspect.measure()` before `metrics.page()` adds the memory, the tasks, the threads, the open files and connections, and the use of the database to the page for Prometheus.

### Secrets, Signatures, and Tokens
`std/crypto` has cryptography with nothing to choose. `seal` hides bytes so that only who has the key can read or change them, and `sign` shows who wrote something:

```ml
import std/crypto

fn main() {
  let key = crypto.new_key()
  let sealed = crypto.seal(key, "a letter".to_bytes(), bound: "customer 7")
  let opened = crypto.open(key, sealed, bound: "customer 7")
  print_line("${opened == Some("a letter".to_bytes())}")   // true

  let mine = crypto.new_signing_key()
  let signature = crypto.sign(mine, "a letter".to_bytes())
  print_line("${crypto.verify(crypto.verifying_key(mine), "a letter".to_bytes(), signature)}")   // true
}
```

A program keeps its key as text, with `crypto.key_to_text` and `crypto.key_from_text`, in a file that is saved with `private: true`, and makes another one for each purpose with `crypto.derive(key, "cookies")`. `crypto.sha256`, `hmac_sha256`, `is_same`, `hex`, and `base64_url` are there as well.

`std/crypto/password` keeps passwords. `matches` takes what the store has for a name, also `None`, and then takes as long as for a wrong password, so that nobody can find out from the time which names exist. After a right one, `needs_new` says whether to keep a new hash, because the old one has less work than new ones have:

```ml
import std/async with Async
import std/crypto/password
import std/random with Random

effect Accounts {
  fn hash_of(name: String) -> Option[String]
  fn keep(name: String, hash: String) -> Unit
}

fn sign_in(name: String, secret: String) -> Bool does Accounts, Random, Async {
  let stored = Accounts.hash_of(name)
  if !password.matches(secret, stored) { return false }
  if stored.map(fn(hash) password.needs_new(hash)) == Some(true) {
    Accounts.keep(name, password.hash(secret))
  }
  true
}
```

`std/crypto/token` makes the signed tokens (JWT) that many services send to each other, and checks them. The key says the algorithm, never the token, and it belongs to one issuer, so a list with the keys of several issuers is safe. `rules` asks for an audience and an end:

```ml
import std/clock with Clock, Duration
import std/crypto/keys
import std/crypto/token with CheckingKey, SigningKey, TokenError
import std/random with Random

fn made(name: String, key: SigningKey) -> String does Clock, Random {
  let claims = token.claims(name, Clock.now().plus(Duration.seconds(600)))
  token.sign({ claims with issuer: Some("accounts"), audience: ["board"] }, key)
}

fn key_of_accounts(pem: String) -> Option[CheckingKey] {
  keys.public_from_pem(pem).and_then(fn(key) token.checking_key(key, issuer: "accounts"))
}

fn who(text: String, key: CheckingKey) -> Option[String] does Clock, Fail[TokenError] {
  let rules = { token.rules(audience: "board") with leeway: Duration.seconds(60) }
  token.check(text, [key], rules).subject
}
```

When another system says which algorithm, which nonce, or which form of a key it wants, the modules `aead`, `digest`, `keys`, `signature`, and `agreement` below `std/crypto` have each of these to choose. A page has only `std/crypto/encoding`, with bytes as text and `is_same`.

### Signing In
`std/session` says who is signed in. A function around the routes gives them the effect `Session[T]`, where `T` is what the program keeps with a session, or `Unit` for nothing more than the person:

```ml
import std/clock with Clock
import std/crypto with Key
import std/http with Refusal, Request, Response, Route
import std/http/route
import std/random with Random
import std/session with Session

fn me(_request: Request) -> Response does Session[Unit] {
  match Session.current() {
    Some(found) => http.response(200, "you are ${found.person}")
    None => http.redirect(303, "/in")
  }
}

fn leave(_request: Request) -> Response does Session[Unit] {
  Session.stop()
  http.redirect(303, "/")
}

fn service(key: Key) -> Array[Route[(Clock, Random)]] {
  [route.get("/me", me), route.post("/leave", leave)]
    |> route.around(fn(request, next) {
      with session.sealed(session.settings(key), request)
      next()
    })
}
```

`Session.start(person, value)` signs somebody in, after a password was right or a provider said who it is. `sealed` keeps all in a cookie that only the service can read. `session.stored` keeps sessions in a store: `with sessions.keep` of `std/redis/sessions` is one in Redis, and a program handles `SessionStore` with a few lines for its database. Then a session is over at once when it is deleted there, and `SessionStore.delete_all(person)` signs somebody out everywhere.

A page with a form puts `Session.form_token()` into a hidden field `form_token`, and the route of the form begins with `session.check_form(request)`. So no other site can send the form with the session of a person. Where browsers reach the service without a proxy that changes headers, `with around.same_site(request, [])` does the same without a field.

`std/oauth` signs people in with an account that they have elsewhere, at Google, Microsoft, GitHub, Apple, Auth0, a Keycloak of your own, or another provider of OpenID Connect:

```ml
import std/clock with Clock
import std/crypto with Key
import std/http with Route
import std/oauth with OAuth
import std/oauth/providers
import std/oauth/sign_in
import std/random with Random
import std/session with Session

fn routes(
  id: String,
  secret: String,
  key: Key,
) -> Array[Route[(OAuth, Clock, Random, Session[Unit])]] {
  let app = oauth.app(providers.google(), id, secret)
  let google = sign_in.at(app, "https://shop.example.com/in/back", key)
  sign_in.routes(google, "/in", fn(_, found) match found {
    Ok(found) => {
      Session.start(found.person.key(), ())
      http.redirect(303, found.to)
    }
    Err(Cancelled) => http.redirect(303, "/")
    Err(problem) => Fail.raise(sign_in.refusal(problem))
  })
}
```

A link to `/in?to=/orders` leads to the provider and back to `/orders`. The provider needs `https://shop.example.com/in/back` in its list. `main` writes `with oauth.connect` once, around the server. `person.key()` says who somebody is. An address for e-mail does not: it can go to somebody else, and only `has_checked_email` says that the provider looked.

A test needs no provider. `with pretend.connect(there)` of `std/oauth/pretend` runs one in the test, and `pretend.agree(answer, "ada")` is what the browser of Ada sends back.

An API that others call with tokens puts `api.checked` around its routes. A route says what it needs, and who asks is in `Bearer.access()`:

```ml
import std/clock with Clock
import std/http with Refusal, Request, Response, Route
import std/http/route
import std/oauth with OAuth
import std/oauth/api with Bearer
import std/oauth/providers

fn place(_request: Request) -> Response does Bearer, Fail[Refusal] {
  api.needs("orders:write")
  http.response(201, "for ${Bearer.access().subject.unwrap_or("nobody")}")
}

fn orders() -> Array[Route[(OAuth, Clock)]] {
  let guard = api.guard(providers.openid("https://id.example.com"), "https://orders.example.com")
  [route.post("/orders", place)]
    |> route.around(fn(request, next) {
      with api.checked(guard, request)
      next()
    })
}
```

The other side gets its tokens with `std/oauth/access`. All requests below the address of the service have one, which is renewed before it ends:

```ml
import std/async with Async
import std/clock with Clock
import std/http with Http, HttpError
import std/http/client
import std/oauth with App, OAuth
import std/oauth/access

type Order = { id: i64 } deriving (Decode)

fn all_orders(app: App) -> Array[Order] does OAuth, Http, Async, Clock, Fail[HttpError] {
  let orders = access.service(app, "https://orders.example.com", ["orders:read"])
  with access.to(orders)
  client.at(orders.address).get("/orders")
}
```

A program for the command line uses `access.on_device`, which shows a code and an address, and waits until the person agreed there.

### Smaller Bytes and Zip Files
`std/compress` makes bytes smaller, and `unpack` brings them back. `Gzip` is the form that everything reads, `Zstd` is fast, and `Brotli` makes text the smallest:

```ml
import std/compress

fn main() {
  let letter = "tea and cake, ".repeat(100).to_bytes()
  let small = compress.pack(Gzip, letter)
  print_line("${small.len() < 100}")                                 // true
  print_line("${compress.unpack(Gzip, small, most: 5000) == letter}")   // true
}
```

A few bytes can stand for a million, so `unpack` stops at a limit, which is 16 MiB if the program names none. For bytes that do not fit into the memory, `pack_parts` stands between the code that makes them and the function that takes them, as in `with write = compress.pack_parts(Gzip, fn(part) http.write(out, part))`. `unpack_parts` is the way back.

`std/compress/zip` puts many files into one:

```ml
import std/compress/zip

fn main() {
  let packed = zip.pack([("letter.txt", "Hello".to_bytes()), ("photos/tea.txt", [])])
  let archive = zip.open(packed)
  for entry in zip.entries(archive) { print_line("${entry.name}: ${entry.size}") }
  print_line(zip.read(archive, "letter.txt").debug())
}
```

`zip.open_file` opens one on the disk, `zip.extract` unpacks it into a folder, and `zip.pack_parts` writes one while it is sent. A name such as `../../etc/passwd`, which would lead out of the folder, is a failure. Both modules are only on the native target.

## 8. Pages
[Start](0-start.md) has the shortest page with a service of its own, and a table of the words that a page is made of. They are in `std/page` and the modules below it, which [a page of their own](6-pages.md) lists.

`asterion new hello --page` writes a page, a list of things to do, and `asterion dev hello` serves it. `targets = ["browser"]` in its `asterion.toml` says that its `main` needs a browser. The program below is whole: it is the file `examples/names_page/src/main.ast`, and `asterion test examples/names_page` and `asterion dev examples/names_page` run it.

A page is a function that says what is on the screen, one element after another, with the effect `Page`. It gives back nothing. The body of an element is a block after the call, the attributes come first in it, and a condition or a loop is the `if` or `for` of the language:

<!-- file: examples/names_page/src/main.ast -->
```ml
import std/page/components with View, button, state
import std/page
import std/page/routes with Routes, route
import std/page/screen
import std/page/visit

/// A list of names that a button makes longer.
fn names_page() -> Unit does View {
  let names = state(["Ada"])
  let shown = names.now()
  page.div {
    page.h1 { page.text("${shown.len()} names") }
    page.ul {
      for name in shown { page.li { page.text(name) } }
    }
    if shown.len() < 3 {
      button("Add") { names.change(fn(old) old.push("Name ${old.len() + 1}")) }
    }
  }
}

fn app() -> Routes { routes.routes([route("/", names_page)]) }

fn main() { screen.run(app()) }

test "the button is there while there are fewer than three names" {
  visit.without_calls {
    let two = visit.open(app(), "/").click("Add")
    assert(two.shows("2 names") && two.written().contains("<li>Name 2</li>"))
    let three = two.click("Add")
    assert(three.shows("3 names") && !three.written().contains("<button"))
  }
}
```

A page is made of **components**. A component is a function with the effect `View` that draws: it says what is there now, and changes nothing. `state(["Ada"])` is what it keeps from one draw to the next, read with `now`. The block of a `button` runs when a person presses it, and only such a block can change a state, with `set` or `change`; the page is then drawn again. A component that a loop draws for each item is drawn inside `keyed(key) { ... }`, so that each one keeps its own state. `routes` says which component is the page of which address, and `screen.run` shows them in the browser.

For forms, lists, and buttons, a component can say what is there with the words of `std/page/intent` instead of elements, such as `intent.section("New note") { ... }`. That is intent only: how it looks is decided by a **design**, a handler of the effect `Intent` that emits elements, such as `plain.design`, which `screen.run` uses. Its elements have classes, such as `field` and `error`, for the styles of the page.

What people fill in is a **form**. This part of a page adds a task when a person presses Add, or Enter in the title:

```ml
let title = state("")
let stage = state(Planned)
let add = fn() {
  let written = title.now()
  let chosen = stage.now()
  let added = ask(Board.exchange) { Board.add(written, chosen) }
  if added.is_ok() {
    title.set("")
    focus("Title")
  }
}
form(add) {
  field("Title", title.now(), fn(text) title.set(text))
  choice("Stage", stage.now(), [Planned, Active, Done], fn(next) stage.set(next))
  submit("Add")
  on_key("Escape") { title.set("") }
}
```

A field shows the value that it is given, and its function gets each change. `choice` shows each value with its `Display`, and `checkbox` is a box to tick. While the code of a form or a button runs, pressing it again does nothing. `focus` gives the focus to a field by its label, and `on_key` hears a key while the focus is inside the element around it.

The code of an event may also wait. So a search starts once typing stops:

```ml
field("Search", typed.now(), fn(text) {
  typed.set(text)
  Async.sleep(Duration.millis(300))
  if typed.now() == text { searched.set(text) }
})
```

A button is busy until its code ends, so what comes later goes into `start`, which runs beside it:

```ml
button("Save") {
  message.set("Saved")
  start {
    Async.sleep(Duration.seconds(3))
    message.set("")
  }
}
```

`query("show", All)` is a state that is kept in the address, for a filter that a person can send to somebody, and `stored("name", "")` one that the browser keeps for the next visit.

A test uses the page as a person does, without a browser: `visit.open(app(), "/").type_into("Title", "Tea").press("Enter")` of `std/page/visit`, and then asks what it shows. It finds a field by its label, and says which there are if there is none. Waiting takes no time in a test.

A page and its service talk through an effect. A package that both depend on declares what the page can ask, and `deriving (Remote)` writes what carries each operation over HTTP with JSON: the type `NotesCall`, `Notes.through`, which turns each operation of the page into a request, and `Notes.serve`, which turns a request back into the operation for the service. Only `api`, the path and a version that a person changes when an older page can no longer use the effect, is written by hand. The service handles `Notes` with its real code, and `remote.answer` gives each request to it. The page gets a request and a function that reads its answer from `remote.exchange`, and the answer is the result of the operation or a `Problem` that says what went wrong. In one file, with a test that runs the page's calls against the service's code in one process, without a network:

<!-- file: tests/conformance/programs/PRG_20_a_page_and_its_service.ast -->
```ml
import std/http with HttpError, Request, Response
import std/remote with Api, Problem

/// What the page can ask of the service, in the package that both use.
pub effect Notes {
  fn list(query: String) -> Array[String]
  fn add(title: String) -> Unit does Fail[String]
} deriving (Remote)

pub fn api() -> Api { Api { path: "/api/notes", version: "1" } }

/// The service: its real code handles `Notes`.
fn stored[T, E](titles: Array[String], body: fn() -> T does (Notes, E)) -> T does E {
  handle body() {
    Notes.list(query) => resume(titles.filter(fn(title) title.contains(query)))
    Notes.add(title) => resume(if title.is_empty() { Err("a note needs a title") } else { Ok(()) })
  }
}

/// The service answers each call with it.
fn route(request: Request) -> Response does Notes {
  remote.answer(api(), request, Notes.serve).unwrap_or(http.response(404, "not found"))
}

/// The page: the request for a call, and what reads its answer.
type Call[T, X] = (Request, fn(Result[Response, HttpError]) -> Result[T, Problem[X]])

fn load(query: String) -> Call[Array[String], Never] {
  remote.exchange(api(), Notes.through, fn() Notes.list(query), fn(result) result)
}

fn save(title: String) -> Call[Unit, String] {
  remote.exchange(api(), Notes.through, fn() Notes.add(title), fn(result) result)
}

test "the page's calls are answered by the service's code in this process" {
  let (request, answer) = load("t")
  let response = stored(["tea", "cake", "toast"]) { route(request) }
  assert(answer(Ok(response)) == Ok(["tea", "toast"]))
  let (request, answer) = save("")
  assert(answer(Ok(stored([]) { route(request) })) == Err(Failed("a note needs a title")))
}
```

A failure that the operation declares, as `Fail[String]` of `add`, reaches the page as `Failed` with the failure of that one call. A problem of the call itself, as a service that cannot be reached, one of another version, or a value that the check of an opaque type refused (`Invalid` with its place), is `OnTheWay` with a `CallProblem`. Both are a `Problem` of `std/remote`, so the answer is one `Result`, and the body of the call needs no `try`. For an operation that cannot fail, as `list`, its type says `Problem[Never]`.

Next to `api`, `deriving (Remote)` also writes `Notes.exchange(body, answer)`, which is `remote.exchange` with `api()` and `Notes.through` filled in. In a page of components, `ask` takes it and waits for the answer, so that each call is one line, and `live` loads data with it. From `examples/notes_components/src/app.ast`:

```ml
let add = fn() {
  if let Some(input) = checked(draft) {
    let added = ask(Notes.exchange) { Notes.add(input) }
    if let Some(note) = taken(draft, added) {
      draft.send(Cleared)
      focus("Title")
      on_added(note)
    }
  }
}
```

The page tells a `Problem` in its own words, as "Load the page again" for `OtherVersion`; `Problem` also implements `Display`, with plain texts such as "the service cannot be reached: ...". `examples/notes_shared`, `notes_components`, and `notes_api` are a whole page and service written this way: the shared package declares `Notes` and `api`, the page performs `Notes` and its tests compare the calls, and the service handles `Notes` with the stored notes. Everything else that the service answers is an ordinary route beside `remote.answer`, which gives `None` for a path that is not the API's. `GET /import?url=...` is one: it is not a call of the page, and it reads a list from a server that need not be written in Asterion, with `http.get` and a hand-written decoding, as `examples/web_server` and `examples/fetch_all` also show without `std/remote`. From the root of the repository, to run the example and open the page:

```sh
asterion build examples/notes_components
asterion run examples/notes_api -- /tmp/notes examples/notes_components
open http://127.0.0.1:8082/
```

The first folder keeps the notes and the second is the page. `NOTES_ADDRESS` changes the address.

`list` and `stats` only read, so the shared package names them after `Remote`: `} deriving (Remote(list, stats))`. A page sends them with `GET`, with each argument as JSON in the query, so they can be linked and sent again, and the service refuses `GET` for every other operation, so neither a link nor a browser that loads a page ahead ever changes a note. The same calls with `curl`, as a program that is not a page would write them, with what the service answered:

```sh
curl -s -X POST http://127.0.0.1:8082/api/notes/add -d '{"input":{"title":"Tea","text":"green"}}'
# {"id":1,"title":"Tea","text":"green","created_ms":1797697093636}
curl -s 'http://127.0.0.1:8082/api/notes/list?query=%22tea%22'
# {"version":"1","value":[{"id":1,"title":"Tea","text":"green","created_ms":1797697093636}]}
curl -s http://127.0.0.1:8082/api/notes/stats
# {"version":"1","value":{"notes":1,"requests":3}}
curl -s http://127.0.0.1:8082/api/notes/add
# {"problem":"a call is sent with POST"}
```

A text in the query has its quotes, `%22`, because each value is its JSON; `curl -G --data-urlencode 'query="tea"'` writes them. A read with `POST` and the arguments in the body works as well.

A call of a page waits at most 30 seconds for its answer. A service that takes the connection and never answers then gives `OnTheWay(Unreachable(...))`, as a service that is not running does, and the notes page says, after 30.2 seconds:

```text
The notes service cannot be reached (`/api/notes/list?query=%22%22`: the time to wait for an answer ran out (no answer within 30s, request bdb96a53f2a8e71f)).
```

In a browser, each request of a page has a `request-id`, which the text names and the log of the service shows beside the operation, so a person who reports the text gives what finds the call: `GET /api/notes/list 200 1ms list request bdb96a53f2a8e71f`. Nothing is sent again by itself. Data that was loaded is asked for again with `reload`, as the "Try again" of the notes page does. A call that changes something is left to the person, because the service may have done it although no answer came.

A page that is open while the service is updated gets the text "Load the page again", because every call carries the version of `api`. `asterion api check examples/notes_shared` says when that version has to change: it compares the API with `api.lock`, the one that was accepted last, and fails with each change that an older page cannot use if the version stayed the same. `asterion api accept examples/notes_shared` writes `api.lock` once the API is as it should be, and `asterion build` and `asterion test` warn about such a change at once. `asterion test examples/notes_api` runs the page's code against the service's code in one process, with no network and no browser.

An operation can also give values over time: the notes page shows a note that another page adds, without loading again. The shared effect has `fn changes() -> Stream[Versioned[Change]]`. The service makes a publisher in a scope around `http.serve`, publishes a `Change` with the number of the change, its version, whenever the stored notes change, and answers the operation with a subscription, a channel of the publisher that `Changes.subscribe()` gives. `Notes.receive(request, serving)` in `routes.ast` gives each call to `serving`, the handler of `Notes`, and sends a stream as `text/event-stream`, one JSON value for each change:

```ml
// Around the stored notes: every change is published with its version, and a subscription is a
// channel.
let mut version: u64 = 0
let publish = fn(change: Change) {
  version += 1
  changes.publish(Versioned { version, value: change })
}
handle body() {
  Store.remove(id) => {
    let note = Store.remove(id)
    if note.is_some() { publish(Gone { id, stats: current_stats() }) }
    resume(note)
  }
  Changes.subscribe() => resume(changes.subscribe(64))
  Changes.version() => resume(version)
}
// In the handler of `Notes`: a call of `changes` gets a subscription as a stream.
handle body() {
  Notes.changes() => resume(remote.stream(Changes.subscribe()))
}
```

The page says which stream its data follows where it loads the data, with `live` of `std/page/data`, and says in one function what a change does to what it shows. The runner of the page opens the stream while a component wants it, and closes it when none does:

```ml
let after = fn(notes, change) listed_after(notes, change, searched)
let list = live(Notes.exchange, changes(), after) { Notes.list(searched) }
```

`Opened` comes first, and the page loads the list then, so that it misses no change. `Next(change)` puts a note into the list or takes it out. The list comes with the version at which the service made it, so `live` keeps a `remote.Live` that drops a list that is older than a change that it applied already, and applies the changes that came before the list on top of it. During a search, a new note loads the list for the search again, because only the service knows what matches. `Lost(problem)` and `Ended` pause the updates, and the page listens again two seconds later, so it recovers by itself when the service is back. A subscriber that reads too slowly is dropped, and loads the list again when it listens again. To see it, open the page in two tabs, or watch the changes with `curl -N -X POST http://127.0.0.1:8082/api/notes/changes`.

### The first page comes from the server
A page that loads its data with its script shows nothing until the script has run and its first calls have come back. The notes service sends the first page complete instead: it draws the page's own components, answers their first loads itself, and sends the HTML with the notes in it. The script then takes the page over without a flash and without asking again for what it has. The page's code does not change for it. The service writes, in `examples/notes_api/src/components_page.ast`:

```ml
fn answered(
  page: Request,
  call: Request,
) -> Option[Response] does Store, Requests, Changes, Http, HttpParts, Async {
  let _ = Requests.next()
  Notes.receive(render.sent_by(page, call), routes.serving)
}

pub fn for_request(
  request: Request,
) -> String does Store, Requests, Changes, Http, HttpParts, Async {
  let page = render.first_page(app.app(), request.url, fn(call) answered(request, call))
  "<main id=\"app\">${page.content}</main>${page.answers}"
}
```

`render.first_page` draws the page of the address, and does the loads that the draw wants with `render.settled`: each request goes to `answered`, and the page is drawn again with its answer, until no load is left that the server should do. A stream, a call that changes something (only `GET` is answered), and every request after the sixteenth are left for the page. Here the API being an effect pays off: `routes.serving`, the handler that answers the calls that come over HTTP, answers these in the same process, and no request leaves it. `render.sent_by` gives each call the cookies of the request for the page, so a handler that asks `Caller` who calls sees the person who asked for the page.

The last draw is the HTML. The answers that were used go after it, as JSON in `<script type="application/json" id="page-answers">`, with every `<` written as `\u003c`, so that no text of a note can end the element. In the browser, `screen.run` plays the same first draws again with `render.settled`, and each request that is the same as one in the page, with the same method, URL, headers, and body, gets its answer from there instead of from the network. So the page starts with what the server had, and does what is left. The first time it draws, it takes over the elements that the server wrote, one by one, so an element keeps its place, its focus, and what a person typed, ticked, or chose in it before the script ran, and the page hears that as if it happened now. The service sends such a page with `cache-control: no-store`, because it holds the notes of the moment.

A page that comes from a server of files has no answers in it, and loads its data with its script as before. A page that is written on the server has to obey two things: its first calls are reads, and what a component draws comes from its state and its loads, not from the browser. The effects of `View` see to the second one. A click before the script has run does nothing. The page still loads the list once when its stream of changes opens, because the stream starts at that moment and a note added between the first page and the stream would otherwise be missing.

### A page and its service in one project
A page and the service behind it are two programs. An **app** builds and starts them together. It is a workspace (part 11) whose `asterion.toml` says which package is the page and which one the service, and through which variables of the environment the service learns its address and where the files of the page are. This is the one of `examples/projects_board`, a board with accounts and a list of projects that stays current on every open page:

```toml
[workspace]
packages = ["board_api", "board_page", "board_service"]

[app]
page = "board_page"
service = "board_service"
address = "BOARD_ADDRESS"
files = "BOARD_FILES"
```

`asterion dev examples/projects_board` builds the page as JavaScript and the service as an executable, starts the service, and serves both at one address. A change builds only what it touches, and starts the service again only if the service changed; the errors of either build are shown over the page. The service ends with `asterion dev`, however that ends.

`asterion build examples/projects_board` writes the folder `dist` to put on a server: the executable `board_service`, and `page` with the files of the page, which the service sends itself. It listens where `BOARD_ADDRESS` says, and with a certificate it speaks TLS:

```sh
asterion build examples/projects_board
cd examples/projects_board/dist
export BOARD_ADDRESS=0.0.0.0:8443 BOARD_FILES=page BOARD_DATA=/var/lib/board.json
BOARD_CERTIFICATE=cert.pem BOARD_KEY=key.pem ./board_service
```

The example also shows accounts. `password.hash` of `std/crypto/password` makes the text to keep instead of a password, and `password.matches` compares a password with it. Whoever signs in gets a session of `std/session`, which the service keeps with its other data. `elsewhere.ast` adds signing in at a provider of OpenID Connect, if the environment names one. The checks of a name, a password, and a title are functions of `board_api`, so the page says at once what the service would refuse.

### A service that calls another service
`examples/orders` is a service whose own code calls another service, `examples/stock`. Each of the two APIs is an effect in a package of its own, `stock_api` and `orders_api`, next to its `api`:

```ml
/// What the stock service can do.
pub effect Stock {
  /// How many of `item` are on the shelf, 0 for an item that it does not have.
  fn left(item: String) -> i32
  /// Takes `count` of `item` from the shelf, and gives how many are left.
  fn reserve(item: String, count: i32) -> i32 does Fail[StockProblem]
} deriving (Remote(left))

/// Where the stock service answers calls of `Stock`.
pub fn api() -> Api { Api { path: "/api/stock", version: "1" } }
```

The real code of the order service is an ordinary handler of `Orders`. It uses `Stock` as it would use any other effect, and does not know that the stock is in another program:

```ml
fn place(item: String, count: i32) -> Order does Stock, Book, Fail[OrderProblem] {
  if count < 1 { Fail.raise(NoCount) }
  match try Stock.reserve(item, count) {
    Ok(_) => Book.keep(item, count)
    Err(problem) => Fail.raise(refused(problem))
  }
}

pub fn taking_orders[T, E](body: fn() -> T does (Orders, E)) -> T does Stock, Book, E {
  handle body() {
    Orders.place(item, count) => resume(try place(item, count))
    Orders.placed() => resume(Book.all())
  }
}
```

Next to `fn api() -> Api`, `deriving (Remote)` writes one phrase for each side. `Stock.at(address) { ... }` says that `Stock` is answered by the service at that address, and `Orders.receive(request, taking_orders)` says that a request asks for `Orders`, which `taking_orders` does; it gives `None` for a request that is not a call of `Orders`. `main` starts what the service keeps, the orders, and serves; each request is answered by `answer`, and `logged` writes a line for it:

```ml
fn main() {
  Console.print_line("the order service is at http://${address()}, the stock at ${stock_url()}")
  taking.in_memory {
    http.serve(address(), [route.all(fn(request) logged(request, answer(request)))])
  }
}

pub fn answer(request: Request) -> Response does Http, Async, Env, Book {
  let answered = try Stock.at(stock_url()) { Orders.receive(request, taking.taking_orders) }
  match answered {
    Ok(Some(response)) => response
    Ok(None) => http.response(404, "not found")
    Err(problem) => remote.unavailable(orders_api.api(), request, problem)
  }
}
```

`Stock.at` is inside `answer`, around one request, and not around `http.serve`. A call that does not reach the stock service ends the code under `at` with a `CallProblem`, so here it ends one request, which gets 503 with the reason from `remote.unavailable`, and the service goes on. Around `http.serve`, the same problem would end the server. `at` also waits at most 30 seconds for each answer; another limit is the long form, `Stock.through(fn(call) remote.send_within(stock_api.api(), address, limit, call)) { ... }`.

A test runs `place` against the real code of the stock service in one process, with no calls at all, because without `at` the effect is handled by the shelf directly:

```ml
test "an order takes the items from the stock, and the stock refuses more than it has" {
  let result = shelf.shelf(rows()) {
    with taking.in_memory
    with taking.taking_orders
    let first = try Orders.place("tea", 2)
    let second = try Orders.place("tea", 2)
    let none = try Orders.place("tea", 0)
    (first, second, none, Orders.placed(), Stock.left("tea"))
  }
  let order = Order { number: 1, item: "tea", count: 2 }
  assert(
    result
      == (
        Ok(order),
        Err(OrderProblem.NotInStock { item: "tea", left: 1 }),
        Err(OrderProblem.NoCount),
        [order],
        1,
      ),
  )
}
```

Another test of `examples/orders` answers requests of the order service with `Http` answered by the `answer` of the stock service, with `http.answered`, so that both services are run as they are over HTTP. With both programs running, from the root of the repository:

```sh
asterion run examples/stock &
asterion run examples/orders &
curl -s -X POST http://127.0.0.1:8091/api/orders/place -H 'request-id: 7c41e0b29a5d83f6' -d '{"item":"tea","count":2}'
# {"number":1,"item":"tea","count":2}
curl -s -X POST http://127.0.0.1:8091/api/orders/place -d '{"item":"tea","count":4}'
# {"type":"NotInStock","item":"tea","left":3}
```

Each service writes a line for each call, with its operation and its `request-id`, if it has one. The first order is in the log of the order service under the ID that `curl` sent:

```text
POST /api/orders/place 200 place request 7c41e0b29a5d83f6
POST /api/stock/reserve 200 reserve
```

When the stock service is stopped, an order gets 503, and the order service goes on answering, as `curl -s http://127.0.0.1:8091/api/orders/placed` shows:

```text
{"problem":"the service cannot be reached: `http://127.0.0.1:8090/api/stock/reserve`: the server refused the connection (connect ECONNREFUSED 127.0.0.1:8090)"}
```

## 9. `local` and `kept`
You rarely write these words yourself, but you will see them in libraries.

**`local` means: use it, but do not keep it.**

```ml
let order = transaction(fn(tx) tx.load(1))   // fine
let saved = transaction(fn(tx) tx)           // error: tx ends with the transaction
```

The signature of `transaction` says so: its `body` gets a `local Tx`.

```ml
fn transaction[T, E](body: fn(local Tx) -> T does E) -> T does Db, E
```

The functions of the library that only read a value, such as `len`, `get`, `contains`, and `fold`, take it as `local`, so you can call them with a `local` value.

```ml
fn plain(count: i32) -> i32 { count + 1 }

fn use(count: local i32) -> i32 { plain(count) + count }

fn total(items: local Array[i32]) -> i32 {
  let mut sum = 0
  for item in items { sum += item }
  sum
}
```

A number, `Bool`, `Char`, or `Unit` is copied when it is passed or stored, so `local` says nothing for it: `use` can pass `count` to `plain`, which does not take a `local` value, and it can be returned or stored like any other value. No other type is like this; a `String`, a record, or an `opaque` type such as `Duration` is not copied.

A `for` loop can go through a `local` `Array`, `List`, `Map`, `Set`, or `Range`. Each item that it binds is `local` too, except for these copied types, so the loop can read `item` but cannot keep it in another array or in a returned value.

A function that you pass to another one is `local` automatically. Here, `map` uses `change`, but cannot keep it:

```ml
fn map[A, B, E](items: List[A], change: fn(A) -> B does E) -> List[B] does E
```

Some functions have to keep it. They write `kept`:

```ml
fn button(text: String, on_click: kept fn() -> Unit) -> Button
```

## 10. JSON
`deriving (Encode, Decode)` lets values of a type be written as JSON and read from it. `Codec` stands for both.

```ml
import std/json

type Item = { name: String, count: i32 } deriving (Eq, Codec)

test "an item as JSON" {
  let text: String = json.encode_text(Item { name: "Tea", count: 2 })   // {"name":"Tea","count":2}
  let item: Item = json.decode_text(text)                                // or Fail[DecodeError]
  assert(text == "{\"name\":\"Tea\",\"count\":2}")
  assert(item == Item { name: "Tea", count: 2 })
}
```

A `DecodeError` says where the JSON does not fit, as text for people, such as `items[3].price`, and as data for programs, `at`, such as `["items", "3", "price"]`, so that a form or a file can show the problem beside the part that has it. `by_check` says that the function of an opaque type refused the value, rather than that the JSON has the wrong form.

An `i64` or `u64` is written as text, as in `"5"`, because a number in JSON cannot hold all of them exactly. The smaller number types are written as numbers.

An `opaque` type checks its values, so reading must not skip the check. It names the function that checks:

```ml
pub opaque type Email = String deriving (Eq, Encode, Decode(parse))

pub fn parse(text: String) -> Email does Fail[String] {
  if text.contains("@") { Email(text) } else { Fail.raise("an address needs an `@`") }
}
```

Money is calculated with `Decimal` from `std/decimal`, which is exact: `0.1 + 0.2 == 0.3`. An amount in the program is `decimal"2.35"`, which the compiler checks. `price.rounded(2)` rounds it, `total.divided(Decimal.from(3), 2)` divides it, and `with_places(2)` writes `1.5` as `1.50`. An `f64` has `with_places` too: `"${share.with_places(1)} %"`.

## 11. Packages
A package is a folder with `asterion.toml` and the modules in `src/`. Names come from other modules with `import`:

```ml
import shop_api with Item, Money   // the package `shop_api`, and two names from it
import std/json                    // used as `json.parse(...)`
```

`import` brings in modules, types, effects, and functions, but not the variants of a type. Import the type, and write the variant alone where the type is expected, or with its type elsewhere:

```ml
import std/http with Method

fn is_read(method: Method) -> Bool { method == Get || method == Head }
let first: Method = Method.Get
```

A variant written alone can also take its type from the effects of a call. In a function with `does Page[Event]`, `page.on_click(Back)` finds that `Back` is an `Event` from `Page[Event]`. If the effects do not decide it, write the type, as `Method.Get`.

`asterion.toml` names the package and what it uses:

```toml
[package]
name = "cart"
version = "1.0.0"

[dependencies]
shop_api = { path = "../shop_api" }
charts = { git = "https://example.com/charts.git", commit = "<the full ID of a commit>" }

[dev_dependencies]
fixtures = { path = "../fixtures" }

[trust]
foreign = ["charts"]
```

- `asterion new shop` makes the folder `shop` with an `asterion.toml`, a small program, and its test. `asterion init` does the same in the current folder, and keeps the files there. With `--library`, the package has a public function in `src/lib.ast` instead of `main`. With `--page`, it is a page for a browser, with `targets = ["browser"]`. With `--app`, `asterion new shop --app` makes a workspace with an API package, a page package, and a service package: a page with a form and its service, a test in each, and `asterion dev` and `asterion build` work at once. Inside a workspace, `asterion new` and `asterion init` add the package to the workspace's list.
- A dependency is a folder, or comes from a Git repository, as `json = { git = "https://example.com/json.git", version = "2.1" }`. This is the newest version that has the Git tag `v2.1.0` or a later one before `v3.0.0`. With `commit` instead of `version`, it is one commit. `asterion.lock` records the version, the commit, and the content hash of each one, so later builds use the same, and a build stops if the content is different.
- A program has one version of each package. If two packages need versions that are not compatible, the build fails and shows who needs what.
- `asterion update` moves packages to the newest compatible versions, and `asterion update json` only this one. `asterion update json@2` moves to a version that is not compatible, and changes `asterion.toml`. It lists what changed, and refuses a package that changed more than its version says.
- `[dev_dependencies]` are only for test files: modules whose names end in `_test`, and those in `tests/` next to `src/`.
- A folder whose `asterion.toml` has `[workspace]` with `packages = ["shop", "shop_api"]` is a **workspace**. Its packages share one `asterion.lock`, and `asterion test` there runs the tests of each.
- Nothing from a package runs when it is fetched or built.
- A package with `extern` declarations can do what its types do not show. A function in an `extern` block can be `pub` or `pub(pkg)`, like any other function, so another module can call it without a wrapper. The program has to name a dependency under `[trust]` only when the program reaches one of its `extern` functions: from `main` for a build or run, or from a test for `asterion test`. The message says which function and the way there. `asterion audit` lists each dependency, its system effects, whether it has `extern` declarations, and for one that has them, whether `main` reaches one and the way there; without `main` it follows every public function, and with `--tests` it also follows the tests and lists under its own heading what only they reach.
- `asterion build` writes the program into `dist`: one executable file for Linux, or for a page `main.js`, which a browser loads, with a `dist/index.html` if the package has no `index.html` of its own. Next to a page it also writes `dist/build.json`, which lists the system effects of `main`, whether the build contains foreign code, every package with its commit and content hash, one hash of all that the build read, and the hash of each file that it wrote. The same input gives the same bytes on every machine, so a build can be checked by building it again.
- `asterion publish` makes the Git tag of the version in `asterion.toml`, such as `v2.1.3`, and prints the command that sends it to others. It first compares the package with its earlier versions, and runs the tests. A version that is too low for what changed is refused, with the smallest one that is allowed. `asterion publish --check` does the same without the Git tag, and with `--against <folder>` it only compares two folders.

A program becomes one of two things: **machine code**, for services and commands, or **JavaScript**, for pages in a browser. A package says which:

```toml
[package]
name = "cart"
targets = ["browser"]
```

- A program without the key is for `native`, which is machine code, and a library is for both. So only a page needs the line.
- Files, connections, web servers, the environment, options of a command, cryptography, databases, and Kafka are only in native programs, and foreign code of JavaScript is only in the browser. The page of each module of [the library](4-library.md) says where it works. Using what a target of the package does not have is an error at the import, also in an editor:

  ```text
  error[PKG-03]: `std/files` works only in native programs, and this module is for the browser
  ```
- A library for both can keep a part for the browser: `browser_modules = ["screen"]` names its modules. `examples/notes_components` does that with `main`, so the notes service can write the first page with the components of the page.
- `asterion test` runs the tests of a library for both as machine code, and checks it for both. `asterion test --target browser` runs them as JavaScript. That needs Node, as the tests of a page do. Nothing else needs it.
- Native programs run on Linux. On another system, `asterion build --target linux-x64` writes one for a machine or a container that has it, and pages work as everywhere.

A page is a program that runs in a browser. Three commands make one and show it:

```text
asterion new --page hello
cd hello
asterion dev
```

`asterion dev` prints an address such as `http://127.0.0.1:8080/` to open in the browser. After each change to a file of the package, it builds the page again and the browser loads it again. If the build fails, the messages are in the terminal and over the page, until the next good build. A page that asks its own server, as `examples/notes_components` asks `examples/notes_api`, names it with `--api http://127.0.0.1:8082`: what is not a file goes there. Ctrl-C ends it.

An editor shows the messages of the compiler while you type, when it runs `asterion lsp`, the **language server**. It shows the same errors and warnings as `asterion test`, also in files that are not open, the type of the code under the cursor with the doc comment of what a name refers to, the way from a name to its declaration, also into the standard library, the outline of a file, what can be written at the cursor (completion) with the parameters of the call around it, it changes a name everywhere it is used (rename), and it formats a file. The editor starts the server itself: Neovim and Helix need a line that names the command, and VS Code an extension with a client for it.

A package can sort its modules into **layers**. A module then imports only from its own layer and from the layers that its layer uses:

```toml
[layers]
domain = { modules = ["domain"], uses = [] }
app = { modules = ["app"], uses = ["domain"] }
adapters = { modules = ["adapters"], uses = ["domain", "app"], foreign = true }
```

### Looking for a mistake
When a program does something else than you think, look at it while it runs. `asterion debug` builds a native program for a **debugger** and starts the one that you have, `gdb` or `lldb`. You then say where it stops, a **breakpoint**, and go on from line to line:

```text
$ asterion debug examples/word_count README.md
(gdb) break main.ast:46
(gdb) run
Thread 3 "program" hit Breakpoint 1, count_text (
    text="# Asterion\n\nA small, strictly typed language for application"...)
    at src/main.ast:46
46	      words += 1
(gdb) info locals
character = '#'
in_word = false
words = 0
lines = 0
(gdb) next
47	      in_word = true
```

These commands of `gdb` are enough for most questions. Pressing Enter does the last one again:

| Command | What it does |
|---|---|
| `break orders.ast:11`, `break orders.total` | Stops at a line, or at the start of a function |
| `run`, `continue` | Starts the program, and goes on after a stop |
| `next`, `step`, `finish` | Goes to the next line, into the function that the line calls, and out of the function |
| `bt`, `up`, `down` | Lists the calls, and goes to the code that called this one, and back |
| `info locals`, `info args`, `print order.lines` | Shows the variables, the parameters, and one value |
| `tasks`, `task 3`, `task main` | Lists the tasks with what they do, and goes to one: then `bt` and `info locals` are about it |

- A panic stops the program where it happened, before it ends, so `info locals` still has the values that led to it.
- `asterion debug --test "the total"` runs the first test with this text in its module and name, and not `main`.
- Ctrl-C stops a program that hangs. `tasks` then says what each task waits for.
- `lldb` has the same commands but for these: `breakpoint set -f orders.ast -l 11`, `frame variable`, and `expression order->lines`. `task 3` lists the calls of a task there, without its variables.
- The program is not optimized, so it is slower than one of `asterion build`, and all tasks run on one thread.

In VS Code, with [our extension](../editors/vscode/README.md) and gdb 14 or later, click left of a line and press F5. The browser debugs a page.

### A container image
Most servers run programs from **images**: a program packed with the files it needs. `asterion build --image` writes one for a native program, as one file and without Docker:

```text
$ asterion build --image shop
wrote shop/dist/shop.tar
it is the image shop:1.4.0 for linux/amd64
its root certificates are those in /etc/ssl/certs/ca-certificates.crt
load it with: docker load --input shop/dist/shop.tar
start it with: docker run --read-only --cap-drop ALL --publish 8080:8080 --env DATABASE_URL=... shop:1.4.0
```

There is nothing in the image but the program, the files that the package names, and, if the program can use TLS, the list of root certificates that says which servers to trust. There is no shell, and the program does not run as root. What it needs is in its `asterion.toml`:

```toml
[image]
files = ["templates"]
ports = [8080]
environment = ["SHOP_ADDRESS=0.0.0.0:8080", "DATABASE_URL"]
```

- `files` are taken along with their paths. The program is started in the folder that has them, so `templates/page.html` is found as with `asterion run`. What starts with `.` inside of a folder, such as `.env`, stays out, and the build says so. If you need such a file, name it too: `files = ["site", "site/.well-known"]`.
- A variable with a value is set in the image, and one without has to be set by whoever starts it. A password or a key belongs to the second kind, because everybody who has the image can read what is in it.
- A server in a container has to listen at `0.0.0.0`: `127.0.0.1` is only the container itself.
- `name = "ghcr.io/acme/shop"` gives the image another name than the package, such as the one that a registry needs. The version of the package is its tag.
- A program that writes files needs a folder from outside, such as `--volume /srv/shop:/data`, which the user 65532 may write to.
- The root certificates are those of the computer that builds, so an image gets new ones when it is built again after an update of the system. `SSL_CERT_FILE=roots.pem asterion build --image` takes them from a file instead.

The image is for the machines whose runtime library is installed: this one, and the other one after `just runtime-for` ([part 2](2-compiler.md)). `--target linux-arm64` builds for that one alone. `asterion build --image` for an app, such as `examples/projects_board`, gives one image of the service with the files of the page in it.

## What Is Missing
Replies that cannot be forgotten, and waiting on several channels at once.

A place that all packages are published to, and time limits, retries, and one log of all calls between a page and its service. They are ideas for later, in [`design/later/`](../design/later).
