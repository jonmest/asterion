# The Language

Everything you can write, in the order in which you need it. Read [Start](0-start.md) before this. Parts 1 to 6 are enough for most programs, so read those and look into the others when you need them. [Services](8-services.md) is about web servers, databases, and other programs on a network, and [the library](4-library.md) lists every function.

A comment such as `// 8` beside a line says what the line gives. To try it, put the functions into `src/main.ast` and the line into `main`, inside of `print_line`:

```ml
fn double(number: i32) -> i32 = number * 2

fn main() {
  print_line(double(4))
  print_line([3, 1, 2].sort().debug())
}
```

`print_line` takes text and numbers. For everything else, write `.debug()` behind it. The tests of the repository compile the code on this page, and run what can run.

## 1. Values and Functions
```ml
fn price(count: i32, each: i32 = 4) -> i32 {
  let whole = count * each
  if count >= 10 { whole - 5 } else { whole }
}

price(2)   // 8
price(2, each: 5)   // 10
```

A function says the types of its parameters and of its result. The compiler finds the types inside of it. The last line is the result, and `return` is only for leaving early. `if` is a value, as `match` is. A parameter with a default value, such as `each`, can be left out, and is given by its name. Only the first one needs no name, as in `files.in_memory(contents: [("a.txt", "old")])`. A default value is one word or one text: a number, `None`, `[]`, `duration"5s"`, or the name of a `let` at the top of a file.

A function with one expression can be written with `=`. One that gives nothing has the result `Unit`:

```ml
fn double(number: i32) -> i32 = number * 2

fn greet(name: String) -> Unit does Console {
  print_line("Hello, ${name}!")
}
```

`does Console` says that `greet` writes to the terminal ([part 5](#5-effects-and-tests)).

`let` gives a value a name, and `let mut` makes a variable that can get another value:

```ml
fn sum_of_even(numbers: Array[i32]) -> i32 {
  let mut sum = 0
  for number in numbers {
    if number % 2 != 0 { continue }
    sum += number
  }
  sum
}

sum_of_even([1, 2, 3, 4])   // 6
```

`sum += number` means `sum = sum + number`. It also works for a field, `state.count += 1`, and a place in an array, `counts[i] += 1`. `for` goes through an array, a map, or a range: `0..3` is 0, 1, 2, and `0..=3` has 3 as well. As in a `let`, a type can follow the name: `for number: i64 in 0..3`. `while` goes on as long as its condition is true, and `break` ends the loop that it stands in. To leave two loops at once, make them a function of their own and use `return`. `&&`, `||`, and `!` are and, or, and not.

A position in an array is a `usize`, and a number is an `i32` unless something says otherwise. So count with a length, or get the position from `enumerate`:

```ml
fn doubled(items: Array[i32]) -> Array[i32] {
  let mut items = items
  for i in 0..items.len() { items[i] *= 2 }
  items
}

fn listed(names: Array[String]) -> Array[String] {
  names.enumerate().map(fn((i, name)) "${i + 1}. ${name}")
}

doubled([1, 2])   // [2, 4]
listed(["tea", "cake"])   // ["1. tea", "2. cake"]
```

If `n` is an `i32`, `for i in 0..n` gives an `i32` as well, and `items[i.to_usize()]` is the element.

A parameter can be `mut` too. The function changes a value of its own, and whoever called it sees nothing of that:

```ml
fn digits(mut number: i32) -> i32 {
  let mut count = 1
  while number >= 10 {
    number /= 10
    count += 1
  }
  count
}

digits(1204)   // 4
```

A **closure** is a function without a name:

```ml
let numbers = [3, 1, 2]
numbers.map(fn(number) number * 2)   // [6, 2, 4]
numbers.filter(fn(number) number > 1)   // [3, 2]
```

If the closure only calls a function, `_` says it shorter: `f(_, 5)` is a function that waits for the argument at the **gap** `_`, as `fn(value) f(value, 5)` does. A call has at most one gap:

```ml
[1, 20].map(i32.min(_, 5))   // [1, 5]
["art", "coffee"].filter("the art of tea".contains(_))   // ["art"]
```

The other arguments are worked out once, when the function is made.

A closure without parameters at the end of a call can be written as a block after it. So `f(a) { ... }` means `f(a, fn() { ... })`:

```ml
let nothing: Option[i32] = None
nothing.unwrap_or_else(fn() { 6 * 7 })   // 42
nothing.unwrap_or_else { 6 * 7 }   // 42
```

The block is still a function: its last line is its value, and `return` cannot leave the function around it.

At the top of a file, `let` makes a value for the whole file. Its type is written, except for a plain number or text. It cannot do anything outside of the program:

<!-- with
test "three more have room" { assert(has_room(3)) }
-->
```ml
let most: usize = 10
let names: Array[String] = ["Ada", "Ben"]

fn has_room(count: usize) -> Bool = names.len() + count <= most
```

### What Stands Before the Dot
| You write | What it calls |
|---|---|
| `text.trim()` | A function for this kind of value. It needs no import |
| `Duration.seconds(5)` | A function that makes a value of a type, or reads one |
| `Files.remove(path)`, `Async.sleep(...)` | An operation of an effect: what a handler answers, and in a test the test |
| `files.read_text(path)`, `json.parse(text)`, `log.info(...)`, `http.get(url)` | Every other function of a module, after the module |
| `price(2)` | A function of this file |

`import std/system/files` at the top of the file brings `files`. `import std/system/files (Files)` brings `Files` as well, for its operations and for the type of a function, as in `does Files`. `asterion doc read_text` says where a function is.

**Which function `value.name()` calls.** A function belongs to the type of its first parameter, and stands in the module of this type: `total(order: Order)` in the file of `Order` is `order.total()`. If the type has no function with this name, it can be one of a trait that the type implements and that your file can name. If your own trait and the type of somebody else both have it, the compiler asks which one you mean: `Order.total(order)` or `Priced.total(order)`. There are no other places, so a function that you write for a type of somebody else is called by its own name: `shout(name)`, or `name |> shout`.

`value |> f` means `f(value)`, so steps read from left to right, also for such a function. For a function with more arguments, `_` says where the value goes, and other code stands in parentheses:

```ml
fn plus(number: i32, more: i32) -> i32 = number + more

3 |> plus(_, 4) |> i32.max(_, 5)   // 7
100 |> i32.clamp(250, 0, _)   // 100
3 |> (fn(number) number * number) |> Some   // Some(9)
```

A closure cannot call itself. A function that does stands at the top of the file, where it can call itself by its name, and gets what it needs as parameters.

## 2. Records, Choices, and `match`
A **record** has several values together. A **sum type** is one of several cases, its **variants**:

```ml
type Order = { id: i32, total: i32 } deriving (Eq, Debug)

type Problem =
  | Empty
  | TooExpensive { limit: i32 }
  | Unknown(String)
  deriving (Eq, Debug)

fn describe(problem: Problem) -> String {
  match problem {
    Empty => "The order is empty."
    TooExpensive { limit } if limit < 50 => "Far too expensive."
    TooExpensive { .. } => "Too expensive."
    Unknown(text) => text
  }
}

describe(TooExpensive { limit: 20 })   // "Far too expensive."
```

If you forget a case, the compiler says which one. When you add a variant later, it shows every place that has to handle it. A sum type with a single variant needs a `|` before it: `type Ready = | Ready`.

`deriving` lets the compiler write what a type needs: `Eq` for `==`, `Ord` for `<` and sorting, and `Debug` for `order.debug()`, the text for developers.

Nothing changes after it was made. With `..`, a new record takes over the other fields of an old one, and leaves that alone:

<!-- goes on -->
```ml
let order = Order { id: 1, total: 20 }
let cheaper = { ..order, total: order.total - 5 }
cheaper   // Order { id: 1, total: 15 }
order.total   // 20
```

There is no `null`. A value that may be missing is an `Option`: `Some(5)` or `None`:

```ml
let ages = Map.from_array([("Ada", 36), ("Ben", 41)])
ages.get("Ada")   // Some(36)
ages.get("Cleo").unwrap_or(0)   // 0
ages.get("Ada").map(fn(age) age + 1)   // Some(37)
```

`if let` looks into one case. `let` with `else` takes a value apart and leaves the function if it does not fit, so the code below need not move to the right:

```ml
fn entry(line: String) -> Option[(String, i32)] {
  let [name, amount] = line.split(",") else { return None }
  let Ok(number) = i32.parse(amount) else { return None }
  Some((name, number))
}

fn shown(line: String) -> String {
  if let Some((name, amount)) = entry(line) {
    "${name}: ${amount}"
  } else {
    "nothing"
  }
}

shown("tea,4")   // "tea: 4"
shown("tea")   // "nothing"
```

`(String, i32)` is a **tuple**, a pair without names. Its parts are `pair.0` and `pair.1`.

### A Field by Its Name
`.total`, with nothing before the dot, is a field itself, and not its value in one order. A function takes it as a `FieldOf` a record, and can then read and replace this field in every record it gets:

```ml
import std/core/record (FieldOf)

type Order = { id: i32, total: i32 } deriving (Debug)

fn raised[R](record: R, number: FieldOf[R, i32], by: i32) -> R {
  number.set(record, number.get(record) + by)
}

let order = Order { id: 1, total: 20 }
raised(order, .total, by: 5)   // Order { id: 1, total: 25 }
raised(order, .id, by: 1)   // Order { id: 2, total: 20 }
```

The compiler knows the fields of an `Order`, so `raised(order, .totl, by: 5)` does not compile, and when you rename a field in the editor, `.total` changes as well. The options of a command, settings, and forms take fields in this way. `.pool.size` is the field `size` of the record in the field `pool`. A field is no function: write `orders.map(fn(order) order.total)`.

### A Type That Checks Its Values
Only the file that declares an `opaque` type can make one. So whoever has an `Email` knows that somebody looked at it:

```ml
pub opaque type Email = String deriving (Eq, Debug)

pub fn email(text: String) -> Email does Fail[String] {
  if !text.contains("@") { Fail.raise("an address needs an `@`") }
  Email(text)
}
```

There is no single field that others cannot see: a type is `opaque`, or everyone can read all of its fields and make values of it. To keep one field for yourself, make the type `opaque` and write a function for each field that others may read.

## 3. Text, Numbers, and Lists
Text with values in it is `"${name}: ${count}"`. There is no `+` for text:

```ml
"  Ada  ".trim()   // "Ada"
"a,b,c".split(",")   // ["a", "b", "c"]
"key = value".split_once(" = ")   // Some(("key", "value"))
" to  be ".words()   // ["to", "be"]
["to", "be"].join(" ")   // "to be"
"7".pad_start(3, fill: '0')   // "007"
"Ada".strip_prefix("A")   // Some("da")
```

Text over several lines stands between `"""`. It begins on the line after the first quotes, and what the last quotes are indented by is taken away from every line:

```ml
import std/encoding/json

let tea = """
  {
    "item": "tea",
    "note": "say \"please\""
  }
  """
json.parse(tea)?.at(["item"])   // Some(Text("tea"))
```

A backslash is an ordinary character there, so JSON and patterns stay as they are. `${...}` still puts in a value, and `$${` is the text `${`. It works in front of SQL too:

<!-- with
import std/database (Database, DatabaseError, FromRow, sql)
type Order = { id: i64, total: i64 } deriving (FromRow)
-->
```ml
fn orders_of(name: String) -> Array[Order] does Database, Fail[DatabaseError] {
  database.query(sql"""
    select id, total
    from orders
    where customer = ${name}
    """)?
}
```

### Numbers
A whole number is an `i32` and one with a point is an `f64`, unless its place asks for another type. Lengths and positions are `usize`. Different types are never mixed on their own:

```ml
let count: i32 = 7
count.to_f64() / 2.0   // 3.5
count.to_u8()   // 7
let many: i64 = 5000000000
many.try_to_i32()   // None
i32.parse("12")?   // 12
7 / 2   // 3
-7 % 5   // -2
(-7).modulo(5)   // 3
3.max(4)   // 4
2.pow(10)   // 1024
2.5.to_fixed(2)   // "2.50"
2.345.round(places: 2)   // 2.35
[1, 2, 3].sum()   // 6
```

To write a number of another type, put the name of the type behind it, as in `0i64`, `255u8`, and `1.5f32`. That is the short way for a sum in a loop: `let mut sum = 0i64`.

`to_i32()` stops the program if the number does not fit, as a sum that does not fit and a division by zero do. If all numbers of a calculation are written in the code, as in `1000 * 60 * 60 * 24 * 30`, the compiler warns. With numbers from outside, use `try_to_i32()`, `try_add`, `try_div`, and the [others that cannot stop it](5-safe.md).

One function works for every type of number. `Integer` stands for whole numbers, `Float` for `f32` and `f64`, and `Numeric` for both:

```ml
fn digits[N: Integer](number: N) -> i32 {
  if number / 10 == 0 { 1 } else { digits(number / 10) + 1 }
}
```

There are no operators for the bits of a number, because `|` stands between patterns. They are functions:

```ml
6.bit_and(3)   // 2
6.bit_or(1)   // 7
6.bit_xor(3)   // 5
1.shift_left(4)   // 16
0xF0u8.bit_not()   // 15
```

Money is a `Decimal`, which is exact. The compiler checks a number that is written in the program:

```ml
import std/core/decimal (Decimal)

decimal"0.1" + decimal"0.2" == decimal"0.3"   // true
Decimal.parse("84.50")?.divide(Decimal.new(4), 2)   // Some(decimal"21.13")
decimal"1.5".to_fixed(2)   // "1.50"
```

### Arrays, Maps, and Ranges
```ml
let items = [3, 1, 2]
items.len()   // 3
items[0]   // 3
items.get(9)   // None
items.push(5)   // [3, 1, 2, 5]
items.sort()   // [1, 2, 3]
items.sort(descending: true)   // [3, 2, 1]
items.sum()   // 6
items.find(fn(item) item < 3)   // Some(1)
items.fold(0, fn(sum, item) sum + item)   // 6
items.enumerate()   // [(0, 3), (1, 1), (2, 2)]
items.chunks(2)   // [[3, 1], [2]]
items.group_by(fn(item) item % 2 == 0)   // Map.from_array([(false, [3, 1]), (true, [2])])
["a", "b", "a"].count_by(fn(word) word)   // Map.from_array([("a", 2), ("b", 1)])
Array.repeat(0, 3)   // [0, 0, 0]
```

`items[9]` stops the program, because it is a mistake in it. `get` is for a position that comes from outside.

`items.push(5)` gives a new array, and `items` stays as it is. To collect in a loop, put the new one into the same variable. This is fast, because an array that only one variable has is changed in place:

```ml
fn squares(count: i32) -> Array[i32] {
  let mut found = []
  for number in 1..=count { found = found.push(number * number) }
  found
}

squares(4)   // [1, 4, 9, 16]
```

A `Map` keeps values by key, and a `Set` keeps different values. Whoever goes through one gets the keys in their order, and both change in place in a loop as an array does:

```ml
let stock = Map.from_array([("tea", 4), ("cake", 2)])
let more = stock.insert("bread", 1).update("tea", fn(old) old.unwrap_or(0) + 10)
more.get("tea")   // Some(14)
more.keys()   // ["bread", "cake", "tea"]
Set.from_array([2, 1, 2]).contains(1)   // true
```

A key can be of any type with `Ord`, as with `deriving (Eq, Ord)`. A map sorts its keys when somebody goes through it for the first time, and again after a key was added or removed. A program that takes the first or the last key again and again uses [`SortedMap`](4-library.md#stdcoresorted_map) or `SortedSet`, which keep them sorted.

A range can go backwards or in steps, and be mapped:

```ml
(0..3).reverse().to_array()   // [2, 1, 0]
(0..10).step_by(4).to_array()   // [0, 4, 8]
(1..=3).map(fn(number) number * number)   // [1, 4, 9]
```

`Queue[T]` of `std/core/queue` gives back first what came first. `List[T]` of `std/core/list` is a list whose first element is taken off quickly, for code that calls itself: `[first, ..rest]` is a pattern for it. In all other cases, take an array.

### Patterns
`std/text/regex` finds and changes text with regular expressions, which the compiler checks:

```ml
import std/text/regex

regex"\d{4}".find_all("from 1999 to 2026").map(fn(found) found.text())   // ["1999", "2026"]
regex"\s+".replace("to   be", fn(_) " ")   // "to be"
regex"^${"a.b"}$".is_match("axb")          // false
```

A text in `${}` stands for itself, so one from outside cannot change the pattern. A pattern in `${}` stays one.

The name before the quotes is a **tag**: a function that gets the text and its values apart from each other. So `sql"..."` can send the values to the database on their own. Its signature says which values can stand there: `fn sql(text: Array[String], parts: Array[SqlPart] from ToSql) -> Query` takes every type that implements `ToSql`. A dollar sign is `\\$` in a pattern.

## 4. When Something Fails
A function that can fail says so, with `Fail` and the type of what goes wrong:

```ml
type Problem = Empty | TooExpensive { limit: i32 } deriving (Eq, Debug)

impl Display for Problem {
  fn display(self) -> String {
    match self {
      Empty => "the order is empty"
      TooExpensive { limit } => "the order is above ${limit}"
    }
  }
}

fn check(total: i32) -> i32 does Fail[Problem] {
  if total == 0 { Fail.raise(Empty) }
  if total > 100 { Fail.raise(TooExpensive { limit: 100 }) }
  total
}

fn sum_of_checked(first: i32, second: i32) -> i32 does Fail[Problem] {
  check(first)? + check(second)?
}
```

`Fail.raise` ends the function. `Display` is the text of a value for people.

Whoever calls a function that can fail gets a `Result`, which is `Ok` with the value or `Err` with the problem. There are two things to do with it. `?` after the call takes the value and passes a failure on to whoever called, as in `sum_of_checked`, whose type then has to say it. Or you look at it:

<!-- goes on -->
```ml
fn answer(total: i32) -> String {
  match check(total) {
    Ok(total) => "we ship it for ${total}"
    Err(Empty) => "add something first"
    Err(problem) => "sorry: ${problem}"
  }
}

answer(20)   // "we ship it for 20"
answer(500)   // "sorry: the order is above 100"
```

A `Result` that you do neither with is a mistake, so no failure gets lost. If it does not matter, write `let _ = save(order)`.

These are the short ways to go on with a `Result`, and with an `Option`, which has most of them as well:

| Write | It gives |
|---|---|
| `i32.parse(text)?` | the number, or passes the failure on |
| `i32.parse(text).unwrap_or(0)` | the number, or 0 |
| `i32.parse(text).ok_or("write a number")?` | the number, or fails with an error of your own |
| `load(id).map_err(NotLoaded)?` | the value, or fails with an error made from the old one |
| `i32.parse(text).ok()` | an `Option`, without the error |
| `names.first().ok_or(Empty)?` | the value in an `Option`, or fails |

A function that takes a function can fail if that one can. So one `map` is enough:

```ml
["1", "2"].map(i32.parse)   // Ok([1, 2])
["1", "2"].map(fn(text) i32.parse(text).unwrap_or(0) * 10)   // [10, 20]
```

With a closure, the `?` says what a failure does. Without it, the compiler asks what you mean:

| Write | It gives |
|---|---|
| `texts.map(i32.parse)?` | the numbers, or passes the first failure on |
| `texts.map(fn(text) i32.parse(text)?)?` | the same |
| `texts.map(fn(text) attempt { i32.parse(text)? })` | a `Result` for each text |
| `texts.map(fn(text) i32.parse(text))` | an error: it could be either of the two |

A block after a call works in the same way: `database.transaction { ... }?` has a `?` at its end if something in the block has one. For several calls whose problem you want to look at once, there is `attempt`:

```ml
let sum = attempt { i32.parse("4")? + i32.parse("many")? }
sum.is_err()   // true
```

A function can fail in several ways, and `?` passes all of them on. To look at one, write its type at a `let`, and `?` passes on only the others:

```ml
type OrderError = NoLines | NotEnough deriving (Eq, Debug)

fn place(lines: i32) -> i32 does Fail[OrderError], Fail[String] {
  if lines == 0 { Fail.raise(NoLines) }
  if lines > 100 { Fail.raise("the database is gone") }
  lines * 10
}

fn answer_to(lines: i32) -> String does Fail[String] {
  let placed: Result[i32, OrderError] = place(lines)?
  placed.map(fn(price) "it costs ${price}").unwrap_or("we cannot do that")
}

answer_to(2)   // Ok("it costs 20")
answer_to(0)   // Ok("we cannot do that")
answer_to(500)   // Err("the database is gone")
```

Only the type of a `let` does this, so the line with the `?` says which failure stays. To answer each of them, give a `handle` a clause for each:

<!-- goes on -->
```ml
fn told(lines: i32) -> String {
  handle "it costs ${place(lines)?}" {
    Fail[OrderError].raise(error) => stop "we cannot do that: ${error.debug()}"
    Fail[String].raise(why) => stop "try again later: ${why}"
  }
}

told(2)   // "it costs 20"
told(0)   // "we cannot do that: NoLines"
told(500)   // "try again later: the database is gone"
```

A failure that leaves `main` is written to the error output, and the program ends with exit code 1. Its type needs a `Display`, or is a `String`. So this is how a command says that something is wrong:

```ml
import std/system/env (Env)

fn main() {
  let file = Env.arguments().first().ok_or("name a file, as in `asterion run report sales.csv`")?
  print_line("reading ${file}")
}
```

What is written is the text of the failure and nothing else, so `i32.parse(text)?` in `main` ends with `error: this is not a number`. It does not say which number or where, because whoever runs the program needs other words than whoever wrote it. Add them where you know them:

```ml
fn price_of(item: String, text: String) -> i32 does Fail[String] {
  i32.parse(text).map_err(fn(error) "the price of ${item}: ${error}")?
}

price_of("tea", "12x")   // Err("the price of tea: this is not a number")
```

In a test, a failure that nobody looked at also has the calls that led to it.

`defer` runs an expression when its block ends, also after a failure:

<!-- with
import std/system/files (FileError, Files)
-->
```ml
fn first_line(path: String) -> Option[String] does Files, Fail[FileError] {
  let file = files.open(path, Read)?
  defer file.close()
  file.read_line()?
}
```

A mistake in the program itself, such as `items[9]`, is not a failure but a **panic**: the program ends with exit code 101, and nothing can catch it. (In a [service](8-services.md#running-a-service), only the request ends.) The message has the calls that led there:

```text
panic: division by zero
  src/main.ast:6 in share
  src/main.ast:21 in main
```

## 5. Effects and Tests
A function that only calculates is called **pure**. Everything else says after `does` what it does: `Console` for the terminal, `Files` for files, `Fail[Problem]` for a failure. These are **effects**. The compiler checks them, so the first line of a function tells you all that it can do.

You can declare effects of your own. This one says what can be asked for, and not how it is done:

```ml

type Order = { id: i32, total: i32 } deriving (Eq, Debug)

effect Store {
  fn load(id: i32) -> Order
  fn save(order: Order) -> Unit
}

fn apply_discount(id: i32) -> Unit does Store {
  let order = Store.load(id)
  Store.save({ ..order, total: order.total - 5 })
}
```

Whoever calls `apply_discount` has to provide a `Store`, with a **handler**. This one always has the same order, which is enough for a test:

<!-- goes on -->
```ml
test "a discount is saved" {
  let mut saved = 0
  handle apply_discount(1) {
    Store.load(id) => Order { id, total: 20 }
    Store.save(order) => saved = order.total
  }
  assert(saved == 15)
}
```

Each operation has a clause, and **the value of the clause is the answer**: the code that called the operation goes on with it. A clause is like a function with the parameters and the result of its operation, so `return` answers early. A program uses another handler, which asks a database, and `apply_discount` stays the same. So there are no mocks and nothing to inject.

A clause can do two more things, and each has its own word:

| To | Write |
|---|---|
| answer the operation | the value |
| end the `handle`, so that the rest of the code under it does not run | `stop value`. The value is that of the whole `handle` |
| do something after the code under the `handle` | `resume(value)` for the answer, and then the rest, as [below](#code-after-the-answer) |

In Koka, OCaml, and Effekt, a clause says each time how the code goes on, with `resume` or `continue`. Here it goes on with the value of the clause, and `stop` is the word for the other case.

**A clause does not call itself.** An operation that a clause uses goes to the next handler further out, also the one of its own name. So `Http.ask(call) => Http.ask(call)?` passes a request on, and a clause can write it down or change it first.

### Handlers as Functions
A handler that is used more than once is a function that takes the code as a block. `E` stands for everything else that the code does:

<!-- goes on -->
```ml
/// Runs `body` with these orders. Changes are kept until it ends.
fn orders_in_memory[T, E](orders: Map[i32, Order], body: fn() -> T does (Store, E)) -> T does E {
  let mut orders = orders
  handle body() {
    Store.load(id) => orders.get_or(id, Order { id, total: 0 })
    Store.save(order) => orders = orders.insert(order.id, order)
  }
}

test "a discount is kept" {
  with orders_in_memory(Map.new())
  Store.save(Order { id: 7, total: 20 })
  apply_discount(7)
  assert(Store.load(7).total == 15)
}
```

`with orders_in_memory(orders)` puts the rest of the block under the handler, so the code does not move to the right. It means `orders_in_memory(orders) { the rest }`. It has a `?` only if the function after `with` itself can fail, as in `with postgres.database(url)?`, and not for what fails below it.

**Its name says what the code below gets,** so that a reader sees it without the types: `with postgres.database(url)?` gives a `Database`, and `with redis.client(url)?` a `Redis`. It is a thing and not an action, and `in_memory` stands at its end if that is where it keeps everything. The name of the module counts as well: `log.to_standard_error` needs no second `log`. [Your editor](7-tools.md#in-your-editor) can show the effects at the end of the line.

A name before `=` is a parameter of that block: `with scope = async.scope` means `async.scope(fn(scope) { the rest })`.

An operation can fail. In its clause, `Fail.raise` and `?` give the failure to the code that called the operation, as in a function. An operation has at most one `Fail`, so use one type with several variants for several problems:

```ml
effect Shop {
  fn buy(item: String) -> i32 does Fail[String]
}

fn shop[T, E](body: fn() -> T does (Shop, E)) -> T does E {
  handle body() {
    Shop.buy(item) => if item == "tea" { 4 } else { Fail.raise("we have no ${item}") }
  }
}

shop { Shop.buy("cake") }   // Err("we have no cake")
```

If the work of a clause can fail itself, write `save(order)?`. If the operation cannot fail, or only in another way, that is an error: look at the `Result` in the clause, turn the failure into the other one with `map_err`, or end the `handle` with `stop`.

The value of a `stop` is that of the `handle`, so a failure in it goes to the code around the `handle`. This clause has both kinds. A book that nobody has is a failure of the one call, and without a card, everything ends:

```ml
effect Loans {
  fn borrow(title: String) -> i32 does Fail[String]
}

type LoanError = | NoCard

fn shelf_of(title: String) -> i32 does Fail[String] {
  if title == "Emma" { 3 } else { Fail.raise("we have no ${title}") }
}

fn loans[T, E](
  card: Option[i32],
  body: fn() -> T does (Loans, E),
) -> T does Fail[LoanError], E {
  handle body() {
    Loans.borrow(title) => {
      let number = match card {
        Some(number) => number
        None => stop Fail.raise(NoCard)   // ends the `handle`
      }
      number * 100 + shelf_of(title)?     // goes to whoever called `Loans.borrow`
    }
  }
}
```

`effect App = Store, Shop` gives several effects one name, for functions that need all of them.

### Code after the Answer
`resume(x)` answers with `x` and has a value: that of the code under `handle`, once it is done. A clause goes on with it, so code after `resume` runs at the end. Of several calls, the last one is the first to go on:

```ml
effect Step {
  fn step(name: String) -> Unit
}

/// The names of all steps that `body` takes, in their order.
fn steps_of(body: fn() -> Unit does Step) -> Array[String] {
  handle body() {
    Step.step(name) => {
      let later = resume(())
      [name].concat(later)
    }
    return _ => []
  }
}

steps_of { Step.step("mix"); Step.step("bake") }   // ["mix", "bake"]
```

The last value of such a clause is the result of the `handle`. Few handlers need this: if nothing comes after the answer, write the value alone. What a clause defers runs before its answer, and with `resume` after the rest of the code. A task cannot use a handler around its scope that goes on after it ([part 7](#7-waiting-and-tasks)).

### `main`
A program starts at `main` in `src/main.ast`. It is the only function that may leave out its effects, because nothing calls it. `asterion build` says what they are, as in `the program uses Console, Files`. If you write them, as in `fn main() -> Unit does Console`, everything else is an error. That is good for a program that must never open a connection.

`print_line` and `print` need no import. They write everything that has a `Display`: text, numbers, `Bool`, and types with your own `impl Display`. Lists, `Option`, and records have `.debug()`.

### Looking at a Value
`echo` shows a value while you look for a mistake, with its place and its code, and gives the value back. It works in every function, without a change of its type:

<!-- warns -->
```ml
fn average(prices: Array[i32]) -> i32 {
  echo(prices.fold(0, fn(sum, price) sum + price)) / 3
}
```

```text
src/main.ast:2: prices.fold(0, fn(sum, price) sum + price) = 36
```

`todo()` stands for code that is not written yet, whatever its type is, and stops the program there. Both get a warning, and `asterion build` refuses them. [A debugger](7-tools.md#step-through-a-program) shows more.

### Tests
`asterion test` runs every `test` of a package, and `asterion test --only discount` those with this text in their module or name. A test can be in the file that it checks, or in one whose name ends in `_test`, such as `order_test.ast`.

A test has no effects: it cannot reach a file, the network, or the clock by accident. The library has handlers that need nothing outside:

| Instead of | A test writes |
|---|---|
| `Files` | `with files.in_memory(contents: [("a.txt", "old")])`, and `failing: [("b.txt", NoSpace)]` for paths that fail |
| `Console` | `console.collected(input: "Ada\n") { greet() }`, which gives the result and what was written |
| `Clock` | `with time.clock_at(moment)` |
| `Random` | `with random.seeded(7)` |
| `Async` | `async.simulated { ... }`, in which waiting takes no time |
| `Http` | `http.answered(answer) { ... }`, with your own answers |
| `Log` | `log.collected { ... }`, or `with log.ignored` |
| `Database` | `with sqlite.in_memory`, a real database without a file |

```ml
import std/system/console
import std/system/files (FileError, Files)

fn add_name(name: String) -> Unit does Files, Console, Fail[FileError] {
  let names = files.read_text("names.txt")?
  files.write_text("names.txt", "${names}${name}\n")?
  print_line("added ${name}")
}

test "a name is added" {
  with files.in_memory(contents: [("names.txt", "Ada\n")])
  let (_, written) = console.collected { add_name("Ben")? }?
  assert(files.read_text("names.txt")? == "Ada\nBen\n")
  assert(written.output == "added Ben\n")
}

test "a disk that is full is a failure" {
  with files.in_memory(failing: [("names.txt", NoSpace)])
  let (added, _) = console.collected { add_name("Ben") }
  assert(added.is_err())
}
```

A failure that nothing catches ends a test, and is shown with the calls that led there. A test that takes longer than 60 seconds fails and says what it waits for.

`assert_panics` runs a function that has to panic:

```ml
import std/testing (assert_panics)

test "an index outside of the array stops the program" {
  let items = [1, 2, 3]
  assert(assert_panics { items[9] }.contains("no element at position 9"))
}
```

#### Many Cases in One Test
Two functions run a block again and again, each time with other values. `every_case` tries every combination of a few values. `random_cases` tries as many as you say, by chance, for what has too many:

```ml
import std/testing (Arbitrary, Choices, any, array_of, every_case, one_of, random_cases)

type Role = Owner | Editor | Guest deriving (Eq, Debug, Arbitrary)

fn may_write(role: Role, is_retired: Bool) -> Bool { role != Guest && !is_retired }

test "nobody writes to a retired app" {
  every_case {
    let role: Role = any()
    let is_retired: Bool = any()
    if is_retired { assert(!may_write(role, is_retired)) }
  }
}

type Parcel = { weight: i32, items: Array[i32] } deriving (Debug)

fn parcel() -> Parcel does Choices {
  let items = array_of(1..=20) { one_of(1..=500) }
  Parcel { weight: items.sum(), items }
}

test "a parcel is at least as heavy as each thing in it" {
  random_cases(1000) {
    let { weight, items } = parcel()
    assert(items.all(fn(item) item <= weight))
  }
}
```

In both, `one_of` takes one of an array or a range, `any` makes a value of the type that is written there, and `array_of` makes an array as long as you say. A choice can depend on the ones before it, and a function with `does Choices` can make them for several tests. A type of your own needs `deriving (Arbitrary)` for `any`. `assume(condition)` leaves out a case that says nothing.

A failure shows the values and how to run only this case. `random_cases` looks for a simple one first:

```text
failed main: reversing changes nothing: a case of `random_cases` fails with these values:
    [1, 0]
  an assertion failed
  main.ast:6: assert(items.reverse() == items)
    left:  [0, 1]
    right: [1, 0]
  seed 0: case 3 failed first, and was made simpler 37 times
  only this case: random_cases(100, only: [1, 1, 0, 1, 0, 0, 0]) { .. }
```

The cases are the same ones every time, unless `asterion test --seed 7` asks for others. What has to be new for each case, such as a database, is made inside of the block: a variable outside of it keeps what earlier cases did.

## 6. Programs
### Arguments and Options
`Env.arguments()` gives the arguments as text. For options, `std/system/args` reads them into a record. The comment above a field is its help:

```ml
import std/system/args (Arguments, Program)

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

fn program() -> Program[Options] {
  Program.new("shrink")
    .short(.verbose, 'v')
    .default(.size, 800)
    .positional(.pictures)
}

fn main() -> ExitCode {
  with options = args.run(program())
  for picture in options.pictures {
    print_line("${picture} to ${options.size}")
  }
  exit_code(if options.pictures.is_empty() { 1 } else { 0 })
}
```

`shrink -v --size=400 a.png b.png` runs the code after `with`, and `shrink --help` writes the help. A mistake ends the program with exit code 2:

```text
error: there is no option `--sise`: did you mean `--size`?
`shrink --help` lists the options
```

A sum type is a list of commands, as in `notes add` and `notes list`: each variant holds the record of its options. `command` says something about the options of one:

```ml
import std/system/args (Arguments, Program)

type Command = Add(NewNote) | List deriving (Arguments, Debug, Eq)

type NewNote = { words: Array[String] } deriving (Arguments, Debug, Eq)

let program: Program[Command] =
  Program.new("notes").command(fn(add: Program[NewNote]) add.positional(.words))
args.parse(program, ["add", "buy", "tea"])   // Ok(Add(NewNote { words: ["buy", "tea"] }))
```

`.variable(.size, "SHRINK_SIZE")` reads an option from the environment if it is not given. With `.completions()`, `shrink --completions bash` (or `zsh`, or `fish`) prints what the shell needs, so that the Tab key completes options, commands, and values. `args.parse(program(), ["-v", "a.png"])` does the same for a test, without an effect.

### Files
Everything that needs the disk starts with `Files`. `std/system/paths` changes paths as text.

```ml
import std/system/files (Files)
import std/system/paths

fn main() {
  let report = files.read_text("sales.csv")?.lines().take(10).join("\n")
  files.write_text("report.txt", report)?
  files.write_text("token.txt", "a secret", private: true)?

  {
    with file = files.write("large.csv")?
    for number in 0..1000 { file.write_text("${number}\n")? }
  }

  let mut count = 0
  for line in files.lines("large.csv")? {
    if line.ends_with("7") { count += 1 }
  }
  print_line(count)

  files.copy_folder("photos", "/mnt/backup/photos", leave_out: ["*.tmp"])?
  Files.move("report.txt", "/mnt/backup/report.txt")?

  for entry in files.walk(".", leave_out: [".git"])? {
    if entry.kind == PlainFile { print_line(entry.path) }
  }
  for page in files.find("docs/**/*.md")? {
    print_line("${paths.stem(page)}: ${Files.info(page)?.size} bytes")
  }
}
```

- **Writing:** `write_text` and `write` replace a file as a whole: after a crash there is the old file or the new one, and not a half. `private: true` makes a file that only its user can read.
- **Large files:** `files.lines` and `files.parts` give a file a piece at a time, so it does not have to fit into memory. `files.open(path, ReadWrite)` gives an open file for a program that changes it in the middle: `file.read_at(position, count)`, `file.write_at(position, bytes)`. It is closed when nothing uses it any more.
- **Links** are never followed by `walk`, `copy_folder`, and `remove_all`, so nothing outside of the folder is touched. `walk` fails at a folder that it cannot open, and `walk_results` gives its error and goes on.
- **Paths from outside**, such as a name in a request: `files.inside("uploads", name)` is `None` if the path leads out of the folder, with `..`, from the root, or through a link. `paths.join` never leaves its first path for one that starts at the root, but keeps a `..`.
- **Folders of the user:** `Files.folder(Settings)`, and `Home`, `Data`, `Caches`, `Temporary`, and `Current`.
- **What went wrong** is in the text of a `FileError`: ``cannot move `report.txt` to `/mnt/backup/report.txt`: the disk is full``.

`files.watch` waits for changes. Several that come together are one value of the loop, and new folders are watched as well:

<!-- not run -->
```ml
import std/system/files

fn main() {
  for changes in files.watch("src", leave_out: ["*.tmp"])? {
    for change in changes { print_line("${change.kind.debug()} ${change.path}") }
  }
}
```

With a lock, a program runs only once at a time, also if the last one was killed:

```ml
import std/system/files

fn main() {
  let done = files.locked_now("backup.lock") { print_line("backing up") }?
  if done == None { print_line("another backup runs") }
}
```

`with files.only_reading` around code lets it read and change nothing. [`examples/backup`](../examples/backup) and [`examples/static_site`](../examples/static_site) are whole programs, whose tests need no disk.

`embed.text("schema.sql")` of `std/system/embed` is the content of `src/schema.sql` when the program was built, so a program can carry its files inside itself. `embed.folder("pages")` has all files of a folder.

### Archives
`std/system/zip` and `std/system/tar` read and write archives with the same names. Files go through them in parts, so an archive can be larger than the memory:

```ml
import std/encoding/compress
import std/system/files
import std/system/tar
import std/system/zip

fn main() {
  {
    with file = files.write("photos.zip")?
    with archive = zip.create(file.writer())?
    archive.add_folder("photos", "photos")?
    archive.add("read me.txt", "Photos of 2026".to_bytes())?
  }

  let archive = zip.open_file("photos.zip")?
  for entry in archive.entries() { print_line("${entry.name}: ${entry.size} bytes") }

  tar.extract(compress.unpack_stream(Gzip, files.parts("library.tar.gz")), "library")?
}
```

An archive from a stranger can write nothing outside of its folder, and stops at `most_bytes`, which is 1 GiB if you say nothing.

### JSON
`deriving (Codec)` lets a type be written as JSON and read from it:

```ml
import std/encoding (Codec, DecodeError)
import std/encoding/json

type Item = { name: String, count: i32, note: Option[String] } deriving (Eq, Debug, Codec)

json.encode(Item { name: "tea", count: 2, note: None })   // "{\"name\":\"tea\",\"count\":2,\"note\":null}"
let item: Item = json.decode("{\"name\":\"tea\",\"count\":2}")?
item.count   // 2
let wrong: Result[Array[Item], DecodeError] = json.decode("[{\"name\":\"tea\"}]")
wrong.map_err(fn(error) "${error}")   // Err("line 1, column 2: [0].count: the field is missing")
```

The type says what to read, so write it where nothing else decides it. A field that is missing is `None` for an `Option`, and an error otherwise. `json.encode(value, indent: 2)` is for people. Each type has one form, which is written and read and nothing else: `asterion doc Encode` shows the table of all. A number is a number with all of its digits, also a `Decimal`. A reader in JavaScript rounds those above 2^53, so an id for one is a `Quoted[i64]`, which stands in quotes.

`Decode(email)` after `deriving` lets an `opaque` type check what it reads with its function `email`.

A type whose variants hold nothing is a text, and also the name of a field when it is the key of a map. If a variant holds something, every value is an object, and `tag` says in which field the name of the variant stands:

```ml
import std/core/decimal (Decimal)
import std/encoding (Codec)
import std/encoding/json

type Payment =
  | Paid { amount: Decimal }
  | Free
  deriving (Eq, Debug, Codec(tag: "kind"))

json.encode(Paid { amount: decimal"19.99" })   // "{\"kind\":\"Paid\",\"amount\":19.99}"
json.encode(Free)   // "{\"kind\":\"Free\"}"
```

There is no usual name for this field, so the compiler asks for one. It asks for the names of the values too: nobody could say what the number in `Paid(Decimal)` is called.

A field that the type does not have is a mistake. A type that reads what others send, who add fields when they like, says that it takes no notice of them:

```ml
import std/encoding (Decode, DecodeError)
import std/encoding/json

type Release = { name: String } deriving (Eq, Debug, Decode)
type Loose = { name: String } deriving (Eq, Debug, Decode(unknown: Ignored))

let text = "{\"name\":\"1.2\",\"stars\":7}"
let release: Result[Release, DecodeError] = json.decode(text)
release.map_err(fn(error) "${error}")   // Err("line 1, column 15: stars: there is no field with this name")
let loose: Loose = json.decode(text)?
loose.name   // "1.2"
```

Other programs often have other names. `names` after `Codec` says how all names in a type are written outside, and `as` gives one field or variant another name:

```ml
import std/encoding (Codec)
import std/encoding/json

type User = { user_id: u32, role: Role, homepage as "homepageURL": Option[String] }
  deriving (Eq, Debug, Codec(names: "camelCase"))

type Role = Reader | TeamLead | Owner as "boss"
  deriving (Eq, Debug, Codec(names: "snake_case"))

let lead = User { user_id: 7, role: TeamLead, homepage: None }
json.encode(lead)   // "{\"userId\":7,\"role\":\"team_lead\",\"homepageURL\":null}"
json.encode(Role.Owner)   // "\"boss\""
```

The five ways are `"camelCase"`, `"PascalCase"`, `"snake_case"`, `"kebab-case"`, and `"UPPER_CASE"`. Each trait has its own, so one type can be a row of a table as it is and JSON in another way: `deriving (FromRow, Codec(names: "camelCase"))`. A name after `as` is the same for all of them: settings, options of a command, rows, and CSV. So `as "type"` is also `--type`.

Another program can send a kind that yours does not know, because it is newer, or because you only want some of them. `as _` at the end of the last variant takes every name that the others do not have:

```ml
import std/encoding (Decode, DecodeError)
import std/encoding/json

type Event =
  | Opened as "finding.opened" { id: u32 }
  | Resolved as "finding.resolved" { id: u32 }
  | Other(String) as _
  deriving (Eq, Debug, Decode(tag: "type"))

fn told(event: Event) -> String {
  match event {
    Opened { id } => "opened ${id}"
    Resolved { id } => "resolved ${id}"
    Other(name) => "left out ${name}"
  }
}

told(json.decode("{\"type\":\"finding.closed\",\"by\":\"Ada\"}")?)   // "left out finding.closed"
let broken: Result[Event, DecodeError] = json.decode("{\"type\":\"finding.opened\"}")
broken.is_err()   // true
```

So what is not for you differs from what is broken: a name that is known, without the fields that it needs, is still a failure. Of a message with another name, nothing is looked at but this name. `Other as _` holds nothing, for a program that does not ask which name it was.

A type whose other variants hold nothing can also be written again, if it keeps the name: `type Status = Open | Closed | Other(String) as _ deriving (Codec)`. A message with fields cannot, because only its name is kept, so such a type derives only `Decode`. Options of a command have no such variant: another word there is a mistake.

JSON without a type of yours is a `Value`:

```ml
import std/encoding/json

let answer = json.parse("{\"user\":{\"name\":\"Ada\",\"age\":36}}")?
answer.at(["user", "name"])   // Some(Text("Ada"))
let age: i32 = answer.read(["user", "age"])?
age   // 36
```

A number in it keeps the digits that were written, so `9007199254740993` and `19.90` stay what they are.

### Other formats
YAML, TOML, and CSV have the same functions as JSON, and the same types work with all of them:

```ml
import std/encoding (Codec)
import std/encoding/csv
import std/encoding/toml
import std/encoding/yaml

type Item = { name: String, count: i32 } deriving (Eq, Debug, Codec)

let item: Item = yaml.decode("name: tea\ncount: 2")?
toml.encode(item)?   // "name = \"tea\"\ncount = 2\n"
csv.encode([item])   // "name,count\r\ntea,2\r\n"
```

CSV has one text in each field, so a list or a record in a row does not work there. A mistake in a file says where it is, and all of them come at once:

```ml
import std/encoding (Codec, DecodeError)
import std/encoding/yaml

type Item = { name: String, count: i32 } deriving (Eq, Debug, Codec)

let read: Result[Item, DecodeError] = yaml.decode("name: tea\ncont: 2")
let mistakes = match read {
  Ok(_) => []
  Err(error) => error.mistakes.map(fn(mistake) "${mistake}")
}
mistakes[0]   // "line 1, column 1: count: the field is missing"
mistakes[1]   // "line 2, column 1: cont: there is no field with this name. Did you mean `count`?"
```

For a file that does not fit into the memory, `json.decode_stream` and `csv.decode_stream` read one value after the other. The loop says what a value is: `for visit: Visit in json.decode_stream(files.parts("visits.jsonl"))? { ... }`. A row or a value that is wrong ends such a loop. `csv.decode_results` goes on: it gives a `Result` for each row. For lines of JSON, decode each line of `files.lines` on its own. `std/encoding/base64` and `std/encoding/hex` write bytes as text, and `std/encoding/compress` makes them smaller.

### Settings
`std/system/settings` fills a record from default values, a file, environment variables, and the command line. A later source replaces what an earlier one says:

```ml
import std/core/secret (Secret)
import std/encoding (Decode)
import std/system/env (Env)
import std/system/files (Files)
import std/system/settings (Settings, SettingsError)

type Config = {
  host: String,
  port: u16,
  token: Secret[String],
  log_file: Option[String],
} deriving (Decode)

fn config() -> Config does Env, Files, Fail[SettingsError] {
  Settings.new()
    .default(.host, "localhost")
    .default(.port, 8080)
    .file("shop.toml", optional: true)
    .env("SHOP")
    .arguments()
    .read()?
}
```

`SHOP_LOG_FILE` and `--log-file` both fill `log_file`. A list in a variable is its values with commas between them, as in `SHOP_PORTS=80,443`, and a map or a list of records stands in a file. All mistakes are told at once:

```text
error: shop.toml: line 2, column 1: prot: there is no field with this name. Did you mean `port`?
settings: `token` is missing: set `SHOP_TOKEN` or give `--token`
```

`.host` and `.port` are fields of the `Config`, so the compiler finds a wrong name and a value of another type. A `Secret` that is fine to have in the code, such as the address of a database on your own machine, gets `default_secret(.token, "x7f")`.

A `Secret` cannot be written into a text or into JSON, and a log shows `***` in its place. `config.token.reveal()` gives the value where it is needed.

### Dates and Time Zones
A `Duration` is a length of time, a `Time` a moment, and a `Date` a day in a calendar:

```ml
import std/time (Duration, Time, Zone, date, duration)

duration"1m 30s".to_seconds()   // 90
let start = time"2026-12-22T09:00:00Z"
Time.parse("2026-12-22T09:00:00Z")? == start   // true
"${start.plus(Duration.hours(36))}"   // "2026-12-23T21:00:00.000000Z"
"${date"2027-01-31".plus_months(1)}"   // "2027-02-28"
"${start.to_local(Zone.parse("Europe/Stockholm")?).time}"   // "10:00:00"
(date"2027-01-30"..=date"2027-02-01").to_array().len()   // 3
```

`Clock.now()` is the present moment, and `time.today(zone)` the date there. `Clock.elapsed()` never goes back, so `Clock.elapsed() - start` is how long something took. `Clock.zone()` is the time zone of the machine or of the browser. Patterns write and read dates: `Date.parse_as("22.12.2026", pattern"${Day}.${Month}.${Year}")`, and `day.format(..)` the other way round. Keep the name of the zone with a date in the future, because countries change their clocks. A `Duration` is never negative: use `time.minus(duration)` to go back.

### Other Programs
```ml
import std/system/processes (Command, ProcessError, Processes)

fn branch(folder: String) -> String does Processes, Fail[ProcessError] {
  let git = Command.new("git", ["branch", "--show-current"], folder: Some(folder))
  processes.output(git)?.trim()
}

fn authors() -> String does Processes, Fail[ProcessError] {
  let names = Command.new("git", ["log", "--format=%an"])
  processes.output(names.pipe(Command.new("sort", ["-u"])))?
}
```

No shell reads the arguments, so a name such as `a; rm -rf b` is only a strange name. A program that is not there, or that ends with another exit code than 0, is a failure with what it wrote to its error output. `processes.finish` gives every exit code as a result instead, with all that the program wrote. `within` and `most_bytes` of a `Command` are its limits. In a test, `processes.answered` answers in place of the programs, as in [`examples/repositories`](../examples/repositories).

`processes.started` talks with a program while it runs, and stops it when the block ends:

```ml
import std/system/processes (Command, ProcessError, Processes)

fn follow(path: String) -> Unit does Processes, Console, Fail[ProcessError] {
  with log = processes.started(Command.new("tail", ["-f", path]))?
  for line in log.output_stream().lines()? {
    print_line(line)
    if line.contains("done") { break }
  }
}
```

### How a Program Ends
Ctrl-C, `SIGTERM`, and a closed terminal ask a program to stop. `main` then stops where it waits or at the next thing that it writes, and its `defer` expressions run: a temporary folder is removed, and a transaction is taken back. A [service](8-services.md#running-a-service) lets its requests come to their end first. A second Ctrl-C ends it at once. A loop that only calculates has no place to stop, so the program ends after 2 seconds without its `defer` expressions, unless the loop calls `async.check()`.

If the output is lost, the program stops in the same way. `report | head` ends silently, and a full disk gives `error: cannot write to the standard output: no space left on device` and exit code 1.

To end with your own exit code, `main` gives an `ExitCode`, as above. `console.styled("done", Green)` has a color only if a person sees it, and not in a file or a pipe. `Console.write_error("\r${percent} %")` writes a number that goes up in one place. `console.ask("Name?")` asks a person, and `console.ask_secret("Password?")` does not show what is typed.

## 7. Waiting and Tasks
There is no `await`: a call waits for its result. A function that waits has the effect `Async`. To do something for many items at once, use `async.map`. It works on a few at a time and keeps their order:

```ml
import std/async (Async)
import std/net/http (Http, HttpError)
import std/time (Duration)

fn sizes(addresses: Array[String]) -> Array[usize] does Async, Http, Fail[HttpError] {
  async.map(addresses, parallel: 8, change: fn(address) http.get(address)?.body.len())?
}

fn main() {
  let limit = Duration.seconds(5)
  let found = async.timeout(limit) { sizes(["https://example.com", "https://example.org"])? }?
  match found {
    Some(sizes) => print_line(sizes.debug())
    None => print_line("that took longer than ${limit}")
  }
}
```

`async.each` works on a stream, also on one without an end, such as orders that wait in a table. It asks for the next item only when one can begin: `with order = async.each(waiting(), parallel: 8)`.

If one of them fails, the others are stopped, and the failure goes on. `async.timeout` gives `None` when the time is up, `async.both(a, b)` gives two results of different types, and `async.first([a, b])` the result of whatever ends first. `Async.sleep(Duration.millis(500))` waits. `async.retry { ... }` [tries again](8-services.md#trying-again) after a failure.

### Tasks
A **task** is code that runs while other code goes on. It belongs to a scope, which ends when all of its tasks have ended:

```ml
import std/async (Async)
import std/time (Duration)

effect Pages {
  fn load(name: String) -> String
}

fn fetch_two() -> String does Pages, Async {
  with scope = async.scope
  let first = scope.spawn { Pages.load("intro") }
  let second = scope.spawn { Pages.load("guide") }
  "${first.wait()} ${second.wait()}"
}

test "two pages at once" {
  let pages = async.simulated {
    handle fetch_two() {
      Pages.load(name) => {
        Async.sleep(Duration.seconds(1))
        "<h1>${name}</h1>"
      }
    }
  }
  assert(pages == "<h1>intro</h1> <h1>guide</h1>")
}
```

A task that gives nothing can stand alone: `scope.spawn { save(note) }`. `task.cancel()` stops a task. If a task fails, the others of the scope are stopped, their `defer` expressions run, and the failure leaves the scope. In `async.simulated`, no real time passes, and the tasks take turns in a fixed order. Its clock goes on with every sleep, from 1970 or from the `start` in `async.simulated(start: start) { ... }`, so a test of a whole day is over at once.

Tasks run on several processor cores, so a task cannot change a `mut` variable from outside:

<!-- wrong: EFF-31 -->
<!-- with
import std/async (Async)
-->
```ml
fn count() -> i32 does Async {
  let mut total = 0
  async.scope(fn(scope) { scope.spawn { total += 1 } })
  total
}
```

```text
error[EFF-31]: the block after the call uses the variable `total`, which can change, so it cannot run as a task
  = note: to use the value that `total` has now, copy it first, as in `let now = total`
  = note: give what the task found as its result; for a value that several tasks change, write a `handle` around their scope
```

Let each task give its result, which `wait` returns. If the tasks have to change one thing together, put it into a handler around the scope. A handler deals with one operation at a time:

```ml
import std/async (Async)

effect Counter {
  fn add(amount: i32) -> Unit
}

fn count_visits() -> i32 does Async {
  let mut count = 0
  handle async.scope(fn(scope) {
    scope.spawn { Counter.add(1) }
    scope.spawn { Counter.add(1) }
  }) {
    Counter.add(amount) => count += amount
  }

  count
}

async.simulated { count_visits() }   // 2
```

Another task can come between two operations. So write one operation that does both steps, such as `Counter.add(1)`, and not `get` and then `set`. For something outside of the program, such as a file that is read and then written, `Lock.new()` makes a lock, and `lock.run { ... }` runs code that only one task at a time may run, or five with `Lock.new(at_most: 5)`.

### Channels
Tasks send each other values through a `Channel`. `scope.channel(8)` makes one in which 8 values can wait. `send` waits while it is full, and `for` receives until somebody calls `close`:

```ml
import std/async (Async, Channel)

fn total(count: i32) -> i32 does Async {
  with scope = async.scope
  let numbers: Channel[i32] = scope.channel(8)
  scope.spawn {
    defer numbers.close()
    let _ = attempt { for number in 1..=count { numbers.send(number)? } }
  }
  let mut sum = 0
  for number in numbers { sum += number }
  sum
}

async.simulated { total(4) }   // 10
```

`send` fails with `Closed` after `close`, which is why there is an `attempt` around the loop. [`examples/account_actor`](../examples/account_actor) is a task that owns a bank account and answers messages: `inbox.ask(...)` sends it a question and waits for the answer. If every task waits and nothing can wake one, the program stops and says what each of them waits for.

### Streams
Values that come one after the other are a `Stream`, wherever they come from: the lines of a file, the changes of a folder, the values of a channel. A `for` loop reads one, runs its block, and reads the next one. When the loop ends, also with `break`, `return`, or a failure, it closes the stream, so no file and no connection stays open.

The type says what reading needs: a `Stream[String, (Files, Fail[FileError])]` reads files and can fail. Then a `?` stands after it in the loop, for what goes wrong at any value:

```ml
import std/core/stream (Stream)
import std/system/files (FileError, Files)

/// The names in a list of any size, which has a name in each line.
fn names(path: String) -> Stream[String, (Files, Fail[FileError])] {
  files.lines(path).map(fn(line) line.trim()).filter(fn(name) !name.is_empty())
}

fn main() {
  files.write_text("guests.txt", "Ada\n\n Linus \nGrace\n")?
  for name in names("guests.txt")? {
    print_line("Hello, ${name}!")
    if name == "Linus" { break }
  }
  print_line(names("guests.txt").take(1).to_array()?.debug())
}
```

Nothing is read before the loop asks for it, so a function that gives a stream does not fail itself.

A stream is a value that says how to begin, and reading does not change it. So two loops through the same stream read the file twice, and find what is in it by then:

```ml
import std/core/stream (Stream)
import std/system/files (FileError, Files)

fn main() {
  files.write_text("guests.txt", "Ada\nLinus\n")?
  let names: Stream[String, (Files, Fail[FileError])] = files.lines("guests.txt")
  for name in names? { print_line(name) }   // Ada, Linus
  files.write_text("guests.txt", "Grace\n")?
  for name in names? { print_line(name) }   // Grace

  // Read once, and used as often as you like.
  let all = names.to_array()?.unwrap_or([])
  print_line("${all.len()}: ${all.join(", ")}")
}
```

What cannot begin again says so or gives what is left: a second loop through a channel gets what is still in it, and one through the body of an answer is a panic.

`map`, `filter`, `take`, `concat`, `chunks`, and `fold` are those of arrays, `to_array` gives all values together, and `lines` makes lines of bytes from anywhere. An array is still the simplest thing for values that are all there: a loop through it needs no `?`.

The type of `names` says exactly which effects its values have. To put such a stream together with one of another kind, as with `concat` and the rows of a table, leave room for more, as the functions of the library do: `fn names[E](path: String) -> Stream[String, (Files, Fail[FileError], E)]`.

A stream of your own has three parts: `Stream.new` takes what opens it, what gives the next value, and what closes it. `Stream.unfold` is for everything that is there already, such as a connection, or that is calculated. It remembers something from value to value:

```ml
import std/core/stream (Stream)

fn countdown() -> Stream[i32, ()] {
  Stream.unfold(3, fn(left) if left == 0 { None } else { Some((left, left - 1)) }, fn(_) ())
}

countdown().to_array()   // Some([3, 2, 1])
```

## 8. Pages
[Start](0-start.md) has the shortest page with a service of its own, and a table of the words that a page is made of. They are in `std/web/page`, which [a page of their own](6-pages.md) lists.

`asterion new hello --page` writes a page, a list of things to do, and `asterion dev hello` serves it. `targets = ["browser"]` in its `asterion.toml` says that its `main` needs a browser. The program below is whole: it is the file `examples/names_page/src/main.ast`, and `asterion test examples/names_page` and `asterion dev examples/names_page` run it.

A page is a function with the effect `View` that says what is on the screen, one element after another. It gives back nothing. The body of an element is a block after the call, and a condition or a loop is the `if` or `for` of the language:

<!-- file: examples/names_page/src/main.ast -->
```ml
import std/web/page (PageRoute, View, button, h1, li, route, state, text, ul)
import std/web/page/browser
import std/web/page/visit

/// A list of names that a button makes longer.
fn names_page() -> Unit does View {
  let names = state(["Ada"])
  let shown = names.get()

  h1 { text("${shown.len()} names") }
  ul {
    for name in shown { li { text(name) } }
  }
  if shown.len() < 3 {
    button("Add") { names.update(fn(old) old.push("Name ${old.len() + 1}")) }
  }
}

fn app() -> Array[PageRoute] { [route("/", names_page)] }

fn main() { browser.run(app()) }

test "the button is there while there are fewer than three names" {
  visit.without_calls {
    let two = visit.open(app()).click("Add")
    assert(two.shows("2 names") && two.html().contains("<li>Name 2</li>"))
    let three = two.click("Add")
    assert(three.shows("3 names") && !three.html().contains("<button"))
  }
}
```

A page is made of **components**. A component is a function with the effect `View` that draws: it says what is there now, and changes nothing. `state(["Ada"])` is what it keeps from one draw to the next, read with `get`. The block of a `button` runs when a person presses it, and only such a block can change a state, with `set` or `update`; the page is then drawn again. `route` says which component is the page of which address, and `browser.run` shows them.

What people fill in is a **form**. This part of a page adds a task when a person presses Add, or Enter in the title:

<!-- with
import std/encoding (Codec)
import std/web/page (
  State,
  View,
  choice,
  each,
  field,
  focus,
  form,
  li,
  on_key,
  route,
  state,
  submit,
  text,
  ul,
)
import std/web/page/visit

type Stage = | Planned | Active | Done
  deriving (Eq, Debug, Codec)

impl Display for Stage {
  fn display(self) -> String { self.debug() }
}
-->
```ml
fn tasks_part() -> Unit does View {
  let tasks: State[Array[String]] = state([])
  let title = state("")
  let stage = state(Planned)

  let add = fn() {
    let task = "${title.get()}, ${stage.get()}"
    tasks.update(fn(old) old.push(task))
    title.set("")
    focus("Title")
  }

  form(add) {
    field("Title", title)
    choice("Stage", stage, [Planned, Active, Done])
    submit("Add")
    on_key("Escape") { title.set("") }
  }

  ul { each(tasks.get(), fn(task) task, fn(task) li { text(task) }) }
}
```

A field shows a state and changes it. `choice` shows each value with its `Display`, and `checkbox` is a box to tick. While the code of a form or a button runs, pressing it again does nothing. `focus` gives the focus to a field by its label, and `on_key` hears a key while the focus is inside the element around it. `each` draws the items of a list by their keys, so that each one keeps its own state and its element when the list changes.

A test uses the page as a person does, without a browser, and then asks what it shows. It finds a field by its label, and says which there are if there is none:

<!-- goes on -->
```ml
test "Enter adds a task" {
  visit.without_calls {
    let page = visit.open([route("/", tasks_part)])
    assert(page.type_into("Title", "Tea").press("Enter").shows("Tea, Planned"))
  }
}
```

A form for something that a service gets is a **draft** of its record. Each field of the record has a type that checks its text, and the service checks the same types when it reads the call. So a rule is written once, and a reason stands beside its field, whoever found the mistake:

```ml
import std/encoding (Codec, Decode, Encode)
import std/web/page (Draft, State, View, draft, field, form, submit)

pub opaque type Title = String deriving (Display, Encode, Decode(title))

pub fn title(text: String) -> Title does Fail[String] {
  if text.trim().is_empty() { Fail.raise("a task needs a title") }
  Title(text)
}

type NewTask = { title: Title, days: i32 } deriving (Codec)

fn new_task(tasks: State[Array[NewTask]]) -> Unit does View {
  let task: Draft[NewTask] = draft()
  let add = fn() {
    if let Some(new) = task.read() {
      tasks.update(fn(old) old.push(new))
      task.clear()
    }
  }

  form(add) {
    field("Title", task.text(.title))
    field("Days", task.text(.days), kind: Number)
    submit("Add")
  }
}
```

`task.text(.days)` is what people type, which need not be a number yet. `task.field(.days)` is the value of the field, for a `choice` or a `checkbox`. `task.send(fn(new) Tasks.add(new)??)` also gives the record to a service.

The code of an event may wait, which takes no time in a test. A button is busy until its code ends, so what comes later goes into `start`, which runs beside it:

```ml
import std/async (Async)
import std/time (Duration)
import std/web/page (State, View, button, start)

fn save_button(message: State[String]) -> Unit does View {
  button("Save") {
    message.set("Saved")
    start {
      Async.sleep(Duration.seconds(3))
      message.set("")
    }
  }
}
```

`query("show", All)` is a state that is kept in the address, for a filter that a person can send to somebody, and `stored("name", "")` one that the browser keeps for the next visit.

A page and its service talk through an effect. A package that both depend on declares what the page can ask. Every operation says `Fail[CallProblem]`, because a call to another program may not get through; what the service says if it does is the result, so an operation that can be refused gives a `Result`. Beside the effect stands `api`, with the path, a version that a person changes when an older page can no longer use the effect, and the operations that only read.

`asterion api write` makes two functions from it, in a file that everybody can read. `at` sends each operation to the service at an address, and `answer` answers a request with the handler around it. Nothing else connects the two programs. Here all of it stands in one file, with a test that runs the calls against the service's code in one process, without a network:

<!-- file: tests/conformance/programs/PRG_20_a_page_and_its_service.ast -->
```ml
import std/net/http (Http, Request, Response)
import std/net/remote (Api, CallProblem)

/// What the page can ask of the service, in the package that both use.
effect Notes {
  fn list(query: String) -> Array[String] does Fail[CallProblem]
  fn add(title: String) -> Result[Unit, String] does Fail[CallProblem]
}

let api: Api = remote.api("/api/notes", version: "1")

/// `Notes`, answered by the service at `address`, which has 30 seconds for each call.
fn at[T, E](address: String, body: fn() -> T does (Notes, E)) -> T does Http, E {
  let service = remote.service(api, address)
  handle body() {
    Notes.list(query) => service.call("list").argument("query", query).send()?
    Notes.add(title) => service.call("add").argument("title", title).send_result()?
  }
}

/// The answer to a request that calls `Notes`.
fn answer(request: Request) -> Response does Notes {
  with call = remote.answer(api, request)
  match call.operation() {
    "list" => call.reply(Notes.list(call.argument("query")?))
    "add" => call.reply_result(Notes.add(call.argument("title")?))
    _ => call.unknown()
  }
}

/// The service: its real code handles `Notes`.
fn notes[T, E](titles: Array[String], body: fn() -> T does (Notes, E)) -> T does E {
  handle body() {
    Notes.list(query) => titles.filter(fn(title) title.contains(query))
    Notes.add(title) => if title.is_empty() { Err("a note needs a title") } else { Ok(()) }
  }
}

test "the page's calls are answered by the service's code in this process" {
  with notes(["tea", "cake", "toast"])
  with http.answered(answer)
  with at("")
  assert(Notes.list("t")? == ["tea", "toast"])
  assert(Notes.add("")? == Err("a note needs a title"))
}
```

So `Notes.list("t")?` is the list, or the call did not get through. `Notes.add("")?` is what the service said, and `Notes.add("")??` passes that on as well. A `CallProblem` says what went wrong on the way: a service that cannot be reached, one of another version, or a value that the check of an opaque type refused (`Invalid` with its place). It implements `Display` with words for the person at the page, such as "The service was updated. Load the page again." for `OtherVersion`.

In a page, `with notes_shared.at(remote.here)` stands before a call: `remote.here` is the service that the page came from. From `examples/notes_components/src/app.ast`:

<!-- from: examples/notes_components/src/app.ast -->
```ml
let note: Draft[NoteInput] = draft()
let add = fn() {
  with notes_shared.at(remote.here)
  let added = note.send(fn(input) Notes.add(input)??)
  if added.is_some() {
    note.clear()
    focus("Title")
    on_added()
  }
}
```

Data that is on the page is loaded with `load`, or with `live`, which also follows the changes of others. Both take the call as a block, which **runs more than once**: at each draw up to its request, which does not leave the page then and only says whether it is another one than before, and once more with the answer. So a block has one call, and nothing that takes long:

<!-- from: examples/projects_board/board_page/src/app.ast -->
```ml
let me = load {
  with board_api.at(remote.here)
  Board.me()?
}
```

The line says where a call goes. A page with many calls gives it a name once, in a function of its own, and then writes `with service` before each call. If the calls move to another address one day, one line changes. With `import board_api (at)`:

<!-- with
import std/net/http (Http)
import std/net/remote (Api, CallProblem)

effect Board { fn me() -> Option[String] does Fail[CallProblem] }

fn api() -> Api { remote.api("/api/board", version: "1") }

fn at[T, E](address: String, body: fn() -> T does (Board, E)) -> T does Http, E {
  let board = remote.service(api(), address)
  handle body() { Board.me() => board.call("me").send()? }
}
-->
```ml
/// Calls the service that this page came from.
fn service[T, E](body: fn() -> T does (Board, E)) -> T does Http, E {
  with at(remote.here)
  body()
}
```

`examples/notes_shared`, `notes_components`, and `notes_api` are a whole page and service written this way: the shared package declares `Notes` and `api`, the page performs `Notes`, and the service handles `Notes` with the stored notes. Everything else that the service answers is another arm of the function that answers requests, beside `path"/api/notes/${..}"`, such as `path"/import"`. `GET /import?url=...` is one: it is not a call of the page, and it reads a list from a server that need not be written in Asterion, with `http.get` and a hand-written decoding, as `examples/web_server` and `examples/fetch_all` also show without `std/net/remote`. From the root of the repository, to run the example and open the page:

```sh
asterion build examples/notes_components
asterion run examples/notes_api -- /tmp/notes examples/notes_components
open http://127.0.0.1:8082/
```

With `asterion dev` instead of `asterion run`, the service starts again when you change it. The first folder keeps the notes and the second is the page. `NOTES_ADDRESS` changes the address.

`list` and `stats` only read, so `api` names them: `reads: ["list", "stats"]`. A page sends them with `GET`, with each argument as JSON in the query, so they can be linked and sent again, and the service refuses `GET` for every other operation, so neither a link nor a browser that loads a page ahead ever changes a note. The same calls with `curl`, as a program that is not a page would write them, with what the service answered:

```sh
curl -s -X POST http://127.0.0.1:8082/api/notes/add -d '{"input":{"title":"Tea","text":"green"}}'
# {"id":1,"title":"Tea","text":"green","created_ms":1797697093636.0}
curl -s 'http://127.0.0.1:8082/api/notes/list?query=%22tea%22'
# {"version":1,"value":[{"id":1,"title":"Tea","text":"green","created_ms":1797697093636.0}]}
curl -s http://127.0.0.1:8082/api/notes/stats
# {"version":1,"value":{"notes":1,"requests":3}}
curl -s http://127.0.0.1:8082/api/notes/add
# {"problem":"send `add` with POST: only `list` and `stats` can be sent with GET"}
```

A text in the query has its quotes, `%22`, because each value is its JSON; `curl -G --data-urlencode 'query="tea"'` writes them. A read with `POST` and the arguments in the body works as well.

A call of a page waits at most 30 seconds for its answer. A service that takes the connection and never answers then gives `Unreachable`, as a service that is not running does, and the notes page says, after 30.2 seconds:

```text
The service cannot be reached: no answer within 30s, request bdb96a53f2a8e71f.
```

In a browser, each request of a page has a `request-id`, which the text names and the log of the service shows, so a person who reports the text gives what finds the call: `GET /api/notes/list 200 1ms request bdb96a53f2a8e71f`. Nothing is sent again by itself. Data that was loaded is asked for again with `reload`, as the "Try again" of the notes page does. A call that changes something is left to the person, because the service may have done it although no answer came.

A page that is open while the service is updated gets the text "Load the page again", because every call carries the version of `api`. `asterion api check examples/notes_shared` says when that version has to change: it compares the API with `api.lock`, the one that was accepted last, and fails with each change that an older page cannot use if the version stayed the same. `asterion api write examples/notes_shared` writes `api.lock`, unless such a change has no new version, and `asterion build` and `asterion test` warn about such a change at once. `asterion test examples/notes_api` runs the page's code against the service's code in one process, with no network and no browser.

An operation can also give values over time: the notes page shows a note that another page adds, without loading again. The shared effect has `fn changes() -> Feed[Versioned[Change]] does Fail[CallProblem]`. The service makes a publisher in a scope around `http.serve`, publishes a `Change` with the number of the change, its version, whenever the stored notes change, and answers the operation with a subscription, a channel of the publisher that `Changes.subscribe()` gives. `answer` sends a feed as `text/event-stream`, one JSON value for each change:

<!-- from: examples/notes_api/src/routes.ast -->
```ml
let mut version: u64 = 0
let publish = fn(change: Change) {
  version += 1
  changes.publish(Versioned { version, value: change })
}

handle body() {

  Store.remove(id) => {
    let removed = Store.remove(id)
    if let Ok(Some(_)) = removed {
      publish(Gone { id, stats: current_stats() })
    }
    removed?
  }

  Changes.subscribe() => changes.subscribe(waiting_changes())
  Changes.version() => version
}
```

A change that cannot be saved, as on a full disk, is an `Err` in `removed`. `removed?` gives it to the call that wanted the change, which gets status 503, because it can work later, and nobody hears of a change that did not happen.

The handler of `Notes` answers `Notes.changes()` with `Feed.new(Changes.subscribe().stream())`. A program that is no page goes through the changes with `for change in Notes.changes()?.values()? { ... }`.

The page says which stream its data follows where it loads the data, with `live`, and says in one function what a change does to what it shows. The runner of the page opens the stream while a component wants it, and closes it when none does:

<!-- from: examples/notes_components/src/app.ast -->
```ml
let after = fn(notes, change) listed_after(notes, change, words)

let list = live(news(), after) {
  with notes_shared.at(remote.here)
  Notes.list(words)?
}
```

A change puts a note into the list or takes it out. The list comes with the version at which the service made it, so `live` drops a list that is older than a change that it applied already, and applies the changes that came before the list on top of it. During a search, a new note loads the list for the search again, because only the service knows what matches. When the stream ends, `show` says so, and the page listens again a second later, and more seldom while the service stays away. It then loads the list again, so it misses nothing. A subscriber that reads too slowly is dropped, and recovers in the same way. To see it, open the page in two tabs, or watch the changes with `curl -N -X POST http://127.0.0.1:8082/api/notes/changes`.

### The first page comes from the server
A page that loads its data with its script shows nothing until the script has run and its first calls have come back. The notes service sends the first page complete instead: it draws the page's own components, answers their first loads itself, and sends the HTML with the notes in it. The script then takes the page over without a flash and without asking again for what it has. The page's code does not change for it. The function that answers every request has the pages of the app as an arm, in `examples/notes_api/src/main.ast`:

<!-- from: examples/notes_api/src/main.ast -->
```ml
match (request.path()?, folder) {
  (path"/api/notes/${..}" | path"/import", _) => routes.route(request)?
  (_, Some(folder)) => server.page(app.app(), folder, request, routes.route)?
  _ => http.not_found()
}
```

`server.page` of `std/web/page/server` answers with the page of the app at an address, or with the file in `folder` there. For a page, it draws what is at the address and does the loads that the draw wants: each request goes to the function, and the page is drawn again with its answer, until no load is left. A stream and a call that changes something (only `GET` is answered) are left for the page. Here `routes.route`, the function that answers the calls that come over HTTP, answers these in the same process, and no request leaves it. Each call has the cookies of the request for the page, so a function that looks who calls sees the person who asked for the page. An address without a page gets status 404.

The last draw goes into the element `app` of `index.html`. The answers that were used go after it, as JSON in `<script type="application/json" id="page-answers">`, with every `<` written as `\u003c`, so that no text of a note can end the element. In the browser, the script draws the same first page with these answers, and takes over the elements that the server wrote, one by one: an element keeps its place, its focus, and what a person typed, ticked, or chose in it before the script ran, and the page hears that as if it happened now. The service sends such a page with `cache-control: no-store`, because it holds the notes of the moment.

A page that comes from a server of files has no answers in it, and loads its data with its script. A page that is written on the server has to obey one thing: its first calls are reads. That what a component draws comes from its states and its loads, and not from the browser, is what its effect `View` says. A button that is pressed before the script has run does nothing.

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

The example also shows accounts. `passwords.hash` of `std/crypto/passwords` makes the text to keep instead of a password, and `passwords.matches` compares a password with it. Whoever signs in gets a session of `std/web/sessions`, which the service keeps with its other data. `elsewhere.ast` adds signing in at a provider of OpenID Connect, if the environment names one. The checks of a name, a password, and a title are functions of `board_api`, so the page says at once what the service would refuse.

### A service that calls another service
`examples/orders` is a service whose own code calls another service, `examples/stock`. Each of the two APIs is an effect in a package of its own, `stock_api` and `orders_api`, next to its `api`:

<!-- from: examples/stock_api/src/stock.ast -->
```ml
/// What the stock service can do.
pub(pkg) effect Stock {
  /// How many of `item` are on the shelf, 0 for an item that it does not have.
  fn left(item: String) -> i32 does Fail[CallProblem]
  /// Takes `count` of `item` from the shelf, and gives how many are left.
  fn reserve(item: String, count: i32) -> Result[i32, StockProblem] does Fail[CallProblem]
}

/// Where the stock service answers calls of `Stock`.
pub(pkg) let api: Api = remote.api("/api/stock", version: "1", reads: ["left"])
```

The real code of the order service is an ordinary handler of `Orders`. It uses `Stock` as it would use any other effect, and does not know that the stock is in another program:

<!-- from: examples/orders/src/taking.ast -->
```ml
fn place(
  item: String,
  count: i32,
) -> Result[Order, OrderProblem] does Stock, Book, Fail[CallProblem] {
  if count < 1 { return Err(NoCount) }
  match Stock.reserve(item, count)? {
    Ok(_) => Ok(Book.keep(item, count))
    Err(problem) => Err(refused(problem))
  }
}

pub fn orders[T, E](body: fn() -> T does (Orders, E)) -> T does Stock, Book, E {
  handle body() {
    Orders.place(item, count) => place(item, count)?
    Orders.placed() => Book.all()
  }
}
```

`asterion api write examples/stock_api` made `stock_remote.ast` with `at` and `answer`, which `stock_api` passes on. An effect with an `api` has a file of its own, because what is made imports it. `main` says once where the stock is, and `observed.logged` of `std/net/http/observed` writes a line for each request:

<!-- from: examples/orders/src/main.ast -->
```ml
fn main() {
  print_line("the stock service is asked at ${stock_url()}")
  with log.to_standard_error
  // Where the stock is. With `shelf.stock(shelf.first_rows())` of `examples/stock` in its place, both are one program.
  with stock_api.at(stock_url())
  with taking.book_in_memory
  with taking.orders
  http.serve(address(), answer)?
}

pub fn answer(request: Request) -> Response does Orders, Log, Clock, Random {
  with observed.logged(request)
  orders_api.answer(request)
}
```

`stock_api.at` stands around the whole server. A call that does not reach the stock service gives its `CallProblem` where it is made, so it ends one order: `place(item, count)?` hands it to `answer`, which says 503 with the reason. The next order asks again. `at` waits at most 30 seconds for each answer, and sends nothing twice.

One line decides whether both are one program or two, and the tests run the same orders both ways. Without `at`, the shelf handles the effect directly, and no request is made:

<!-- from: examples/orders/src/orders_test.ast -->
```ml
test "one program" {
  with async.simulated
  with shelf.stock(rows())
  assert(told()? == expected)
}

test "two programs that send each other requests" {
  with async.simulated
  with shelf.stock(rows())
  with http.answered(stock_api.answer)
  with stock_api.at("http://stock.example.com")
  assert(told()? == expected)
}
```

With both programs running, from the root of the repository:

```sh
asterion run examples/stock &
asterion run examples/orders &
curl -s -X POST http://127.0.0.1:8091/api/orders/place -H 'request-id: 7c41e0b29a5d83f6' -d '{"item":"tea","count":2}'
# {"number":1,"item":"tea","count":2}
curl -s -X POST http://127.0.0.1:8091/api/orders/place -d '{"item":"tea","count":4}'
# {"type":"NotInStock","item":"tea","left":3}
```

Each service writes a line for each call. The first order is in the log of the order service under the ID that `curl` sent; a request without one gets a new one:

```text
2026-12-24T14:13:14.711065Z INFO request request_id=7c41e0b29a5d83f6 method=POST path=/api/orders/place status=200 millis=0.797
```

When the stock service is stopped, an order gets 503, and the order service goes on answering. Whoever placed the order reads why, without an address that is of no use to them:

```text
{"problem":"The service cannot be reached: nothing is listening there, so the connection was refused."}
```

The log has the address, for the people who run the service:

```text
2026-12-24T14:14:33.603194Z ERROR request request_id=a856c996bf6b58c5 method=POST path=/api/orders/place status=503 millis=0.362 failure="`http://127.0.0.1:8090/api/stock/reserve` cannot be reached: nothing is listening there, so the connection was refused"
```

A service that answers people has to know who calls. The effect says nothing about it. The function that answers has the request, so it looks at it and gives the handler what it finds, or refuses: status 401 is `SignedOut` for the caller, so that the page shows its form for signing in, and 403 is `Denied` with the reason:

```ml
import std/net/http (Http, Refusal, Request, Response)
import std/net/remote (Api, CallProblem)

effect Cart { fn count() -> i32 does Fail[CallProblem] }

let api: Api = remote.api("/api/cart", version: "1", reads: ["count"])

/// These two are what `asterion api write` makes.
fn at[T, E](address: String, body: fn() -> T does (Cart, E)) -> T does Http, E {
  let service = remote.service(api, address)
  handle body() { Cart.count() => service.call("count").send()? }
}

fn answer(request: Request) -> Response does Cart {
  with call = remote.answer(api, request)
  match call.operation() {
    "count" => call.reply(Cart.count())
    _ => call.unknown()
  }
}

/// What the service does: `http.serve(address, cart)`.
fn cart(request: Request) -> Response does Fail[Refusal] {
  let person = request.cookie("session").ok_or(http.refusal(401, "nobody is signed in"))?
  handle answer(request) {
    Cart.count() => if person == "ada" { 3 } else { 0 }
  }
}

test "who is not signed in has no cart" {
  with http.answered(fn(request) http.answer(cart, request))
  with at("http://shop")
  assert(Cart.count() == Err(SignedOut))
}
```

## 9. Traits
A **trait** is a list of functions that a type offers. Other languages call it an interface. `Display` is one that you have seen. You need your own only for code that works with several types that have something in common:

```ml
/// Something with a price in cents.
trait Priced {
  fn price(self) -> i32

  /// What it costs with tax. A type can write its own.
  fn with_tax(self) -> i32 { self.price() * 125 / 100 }
}

type Tea = { grams: i32 } deriving (Eq, Debug)
type Cup = Small | Large deriving (Eq, Debug)

impl Priced for Tea {
  fn price(self) -> i32 { self.grams * 4 }
}

impl Priced for Cup {
  fn price(self) -> i32 {
    match self {
      Small => 300
      Large => 500
    }
  }
}

Tea { grams: 100 }.with_tax()   // 500
```

A function for every type with the trait names it as a **bound**, after a type parameter. `+` asks for two:

<!-- goes on -->
```ml
fn cheapest[T: Priced](items: Array[T]) -> Option[T] {
  items.min_by(fn(item) item.price())
}

fn list[T: Priced + Debug](items: Array[T]) -> String {
  items.map(fn(item) "${item.debug()} ${item.price()}").join(", ")
}

cheapest([Large, Small])   // Some(Small)
list([Tea { grams: 5 }])   // "Tea { grams: 5 } 20"
```

An `impl` can be for a generic type, with bounds of its own. This stack is one of `Priced` things, and so `Priced` itself:

<!-- goes on -->
```ml
type Stack[T] = { items: Array[T] }

impl[T: Priced] Priced for Stack[T] {
  fn price(self) -> i32 {
    self.items.fold(0, fn(sum, item) sum + item.price())
  }
}

Stack { items: [Small, Large] }.price()   // 800
```

Traits that you often need together can have one name. It stands for all of them, in a bound and after `deriving`:

```ml
import std/encoding (Codec, DecodeError)
import std/encoding/json

trait Kept = Codec + Eq + Debug

type Tea = { grams: i32 } deriving (Kept)

fn comes_back[T: Kept](value: T) -> Bool {
  let read: Result[T, DecodeError] = json.decode(json.encode(value))
  read == Ok(value)
}

comes_back(Tea { grams: 5 })   // true
```

`Codec` is such a name itself: the library has `pub trait Codec = Encode + Decode`.

The operators are traits of the library. `==` is `Eq` and `<` is `Ord`, which are derived. For `+`, write `Add`:

```ml
type Point = { x: i32, y: i32 } deriving (Eq, Debug)

impl Add for Point {
  fn add(self, other: Point) -> Point {
    Point { x: self.x + other.x, y: self.y + other.y }
  }
}

Point { x: 1, y: 2 } + Point { x: 3, y: 4 }   // Point { x: 4, y: 6 }
```

A trait can leave a type open, which each `impl` chooses. `C.Item` is that type, and a bound can ask for one:

```ml
trait Container {
  type Item
  fn first_item(self) -> Option[Self.Item]
}

type Numbers = { all: Array[i32] }

impl Container for Numbers {
  type Item = i32
  fn first_item(self) -> Option[i32] { self.all.first() }
}

fn first_or[C: Container](items: C, other: C.Item) -> C.Item {
  items.first_item().unwrap_or(other)
}

fn plus_one[C: Container[Item = i32]](items: C) -> i32 {
  first_or(items, 0) + 1
}

plus_one(Numbers { all: [4] })   // 5
```

### Different Types in One Array
`Array[Priced]` does not exist: all elements of an array have one type. If you know all kinds, make a sum type of them. If others add kinds later, use a record of functions. A function in a field needs parentheses when it is called, because `shape.area()` looks for a function of the module:

```ml
type Shape = { name: String, area: fn() -> f64 }

fn square(side: f64) -> Shape {
  Shape { name: "square", area: fn() side * side }
}

let shapes = [square(2.0), Shape { name: "point", area: fn() 0.0 }]
shapes.map(fn(shape) (shape.area)())   // [4.0, 0.0]
```

## 10. `local` and `kept`
These words say whether a function may keep what it is given. You need them in two cases.

**A function that keeps a function writes `kept`.** Without it, a function that you are given can only be called. To return it, to store it, or to start it as a task, write `kept` before its type:

```ml
fn both(first: kept fn(i32) -> Bool, second: kept fn(i32) -> Bool) -> fn(i32) -> Bool {
  fn(number) first(number) && second(number)
}

let small = both(fn(number) number > 0, fn(number) number < 10)
small(7)   // true
```

The compiler asks for it:

<!-- wrong: MODE-05 -->
```ml
fn negated(check: fn(i32) -> Bool) -> fn(i32) -> Bool = fn(number) !check(number)
```

```text
error[MODE-05]: this closure uses `check`, which is `local`, so it cannot be returned
  = note: a function that is passed is `local`; write `kept` before the type of `check` to keep it
```

There is a reason for the difference. A closure that is only called can change a `mut` variable around it, as `fn(item) { sum += item }` does. One that is kept cannot, because the variable may be gone by then.

**A function without `does` takes no closure that changes a variable.** Such a function gives the same for the same values, and with a closure that counts, it would not. `does E` says that it has the effects of the function that it gets, and changing a variable is one of them:

<!-- wrong: EFF-59 -->
```ml
fn twice(count: fn(i32) -> i32) -> i32 { count(1) + count(1) }

fn total() -> i32 {
  let mut sum = 0
  twice(fn(n) { sum += n; sum })
}
```

```text
error[EFF-59]: this closure changes `sum`, but `twice` takes only functions without effects
  = note: write `fn twice[E](count: fn(i32) -> i32 does E) -> i32 does E`
```

The type of `total` stays as it is, because nobody outside of it sees `sum`. The functions of the library, such as `map` and `fold`, have `does E` already.

**A value that must not be kept is `local`.** A library gives one to a block when the value ends with the block, such as the scope of `async.scope`. You can use it there, and pass it to parameters that are `local` too. Returning or storing it is an error. The functions of the library that only read a value, such as `len` and `contains`, take it as `local`. Numbers, `Bool`, and `Char` are copied, so the word says nothing for them.

## 11. Packages
A package is a folder with `asterion.toml` and modules in `src/`. Every command finds it from each folder inside of it. Every file is a module, and `src/orders/price.ast` is `orders/price`. `pub` before a declaration lets other modules use it, and `pub(pkg)` only those of the same package:

```text
import orders/price                // a module of this package, used as `price.total(...)`
import std/encoding/json           // a module of the library
import shop_api (Item, Money)   // the package `shop_api`, and two names from it
import std/encoding/json as j      // under another name
```

Types, effects, traits, and functions can be imported by name. Variants cannot: write one alone where its type is expected, as in `status == Paid`, or after its type, as in `Status.Paid`. Modules cannot import each other in a circle.

**A module that grows can become a folder**, without a change for those who import it. `lib.ast` is the module of its folder: `src/orders/lib.ast` is `orders`, beside its parts, such as `src/orders/price.ast`. It is an index, which passes on what others need with `pub import`. This is the one of `std/encoding/yaml`:

<!-- from: stdlib/src/encoding/yaml/lib.ast -->
```ml
/// Reading
pub import std/encoding/yaml/read (decode, parse, parse_all)

/// Writing
pub import std/encoding/yaml/write (encode)
```

Others write `yaml.parse(text)`. In the parts, the declarations have `pub(pkg)`, so that other packages can import them from the index only. A type brings the functions for it in its own file, which are `pub` there. The index passes on each function for it from another file by name, as `encode` here, and then a dot finds it, too. The parts import each other, and never the index. `asterion doc yaml` shows the groups as they are here.

`asterion.toml` names the package and what it uses:

```toml
[package]
name = "cart"
version = "1.0.0"
asterion = "0.1"

[dependencies]
shop_api = { path = "../shop_api" }
rates = { git = "https://example.com/rates.git", version = "2.1", allows = ["Clock", "Http"] }

[dev_dependencies]
fixtures = { path = "../fixtures" }
```

- **`asterion`** is the version of the language that the package is for: 0.1.0 or a later one before 0.2.0. Another version says so and compiles nothing, so what changed in the language does not look like your mistake. `description` and `license` can stand there as well, for people.
- **Dependencies** are folders or come from Git. `version = "2.1"` is the newest version with the Git tag `v2.1.0` or a later one before `v3.0.0`, and `commit = "..."` one commit. `asterion.lock` keeps what was chosen, so later builds use the same. `asterion update` moves to newer versions, and `asterion update rates@3` to one that may break the program.
- **`[dev_dependencies]`** are only for tests: files whose names end in `_test`, and those in `tests/` beside `src/`.
- **`allows`** says what a package may do besides calculating, by its system effects. `shop_api` above may do nothing else: if a function of it that the program reaches reads a file, `asterion check` stops, says which function that is and how the program gets there, and shows the line that would allow it. So does `asterion update` when a new version wants more. What a package does through others that it needs counts as its own. `IO` allows foreign code, which can do everything, whatever its types say. `asterion audit` lists each package with what it can do, what it does here, and what is allowed without need.
- **A workspace** is a folder whose `asterion.toml` has `[workspace]` with `packages = ["shop", "shop_api"]`. Its packages share one `asterion.lock`, and `asterion test` there runs the tests of all. `asterion new` in it adds a package to the list.
- Nothing from a package runs when it is fetched or built.

`asterion new shop` makes a package with a small program and its test. `--library` makes one without `main`, `--page` a page, and `--app` a page with its service. `asterion new .` does the same in the current folder, and keeps the files that are there.

`asterion publish` makes the Git tag of a version. It runs the tests first, compares the public declarations with those of earlier versions, and refuses a number that is too low for what changed. There is no place yet where all packages are listed.

### What a Program Becomes
A program is **machine code** or, for a page, **JavaScript**. `asterion build` writes it into `dist`: one executable for Linux that needs nothing else installed, or `main.js` with an `index.html`. `targets = ["browser"]` under `[package]` says that a program is a page. A library is for both, unless it says otherwise.

Files, web servers, databases, and much of the library are only in native programs. [The library](4-library.md) says for each module where it works, and an import that does not fit is an error:

```text
error[PKG-03]: `std/system/files` works only in native programs, and this module is for the browser
```

- `asterion build --target linux-arm64` builds for the other machine. An `asterion` from `just install` needs `just runtime-for linux-arm64 ~/.cargo/bin` for that once.
- `asterion test --target browser` runs the tests of a library as JavaScript, which needs Node.
- A library for both can keep modules for the browser: `browser_modules = ["screen"]`.
- `dist/build.json` lists what went into a build, with the effects of the program and a hash of each file. The same input gives the same bytes on every machine.

### Layers
A large package can say which of its modules may import which:

```toml
[layers]
domain = { modules = ["domain"], uses = [] }
app = { modules = ["app"], uses = ["domain"] }
adapters = { modules = ["adapters"], uses = ["domain", "app"], foreign = true }
```

## What Is Missing
- Waiting on several channels at once, and a reply that nobody can forget to send.
- A trait as the type of a value, and traits with type parameters.
- A place where packages are published.

Ideas that are worked out are in [`design/later/`](../design/later). None of them is promised.
