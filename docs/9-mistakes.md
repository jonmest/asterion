# Mistakes

The rules that messages name most, each with a wrong and a right program. `asterion doc EXP-39` shows the part of this page about a rule, and then the rule itself.

## EXP-39: There Is No Such Function
Wrong:

<!-- wrong: EXP-39 -->
```ml
fn count(names: Array[String]) -> usize { names.size() }
```

The function has another name here: `asterion doc Array` lists all that an array has.

```ml
fn count(names: Array[String]) -> usize { names.len() }
```

For a type of your own, write the function in the file of the type, and call it as `order.total()`. For any other type, write a function and call it by its name, as `shout(name)` or `name |> shout`:

```ml
fn shout(name: String) -> String { "${name.to_upper()}!" }

"tea" |> shout   // "TEA!"
```

A function in a field needs parentheses: `(shape.area)()`.

## EXP-67: Which Field Is Meant
Wrong:

<!-- wrong: EXP-67 -->
```ml
type Order = { id: i32, total: i32 }

fn totals(orders: Array[Order]) -> Array[i32] { orders.map(.total) }
```

`.total` is a field, for functions that take one, such as `default(.port, 8080)` of `std/system/settings`. It is no function. What gives the total of an order is one:

```ml
type Order = { id: i32, total: i32 }

fn totals(orders: Array[Order]) -> Array[i32] { orders.map(fn(order) order.total) }
```

Where nothing says which record has the field, write its type: `let total: FieldOf[Order, i32] = .total`.

## EFF-06: The Type Does Not Say What the Function Does
Wrong:

<!-- wrong: EFF-06 -->
```ml
fn age(text: String) -> i32 {
  print_line("reading ${text}")
  i32.parse(text)?
}
```

A function says after `does` what it does outside of itself, and how it can fail. Only `main` may leave it out. Whoever calls `age` then has to pass that on with a `?` and say the same, or look at the `Result`.

```ml

fn age(text: String) -> i32 does Console, Fail[NumberError] {
  print_line("reading ${text}")
  i32.parse(text)?
}
```

To look at a value while you search for a mistake, use `echo(value)`, which needs nothing in the type.

## EFF-19: A Forgotten `?`
Wrong:

<!-- with
import std/system/files (FileError, Files)
-->
<!-- wrong: EFF-19 -->
```ml
fn lines(path: String) -> Array[String] does Files, Fail[FileError] {
  Files.read_text(path).lines()
}
```

A call that can fail gives a `Result`: `Ok` with the value, or `Err` with the problem. `?` after it takes the value out, and passes the failure on to whoever called. The type of the function has to say that, with `Fail` after `does`:

<!-- with
import std/system/files (FileError, Files)
-->
```ml
fn lines(path: String) -> Array[String] does Files, Fail[FileError] {
  Files.read_text(path)?.lines()
}
```

Or look at the `Result`, and nothing has to be said:

<!-- with
import std/system/files (Files)
-->
```ml
fn lines_or_none(path: String) -> Array[String] does Files {
  Files.read_text(path).unwrap_or("").lines()
}
```

If the function fails with another error than the one it called, change it before the `?`: `.ok_or("cannot read ${path}")?`, or `.map_err(NotRead)?` for a variant that holds the old one.

If a call can fail in several ways, `?` passes all of them on. To look at one, write its type, as in `let placed: Result[i64, OrderError] = place(order)?` (`EFF-50`).

A `?` can also be missing in a block. `within(limit) { send(mail) }` gives a `Result` in a `Result` then, which is `Ok` even if `send` failed. The compiler warns where nobody looks at the inner one (`EFF-52`): write `within(limit) { send(mail)? }`.

In a closure with a parameter, a missing `?` is an error (`EFF-60`), because `mails.map(fn(mail) send(mail))` would go on after a failure without a word. Write `mails.map(send)?` to stop at the first one, or `mails.map(fn(mail) attempt { send(mail)? })` for a `Result` of each.

## EFF-59: A Closure Changes a Variable
Wrong:

<!-- wrong: EFF-59 -->
```ml
fn each(items: Array[i32], step: fn(i32) -> Unit) -> Unit {
  for item in items { step(item) }
}

fn sum(items: Array[i32]) -> i32 {
  let mut sum = 0
  each(items, fn(item) { sum += item })
  sum
}
```

A function without `does` gives the same for the same values. So it takes no function that changes a variable outside of itself, or that sees one change. With `does E`, it has the effects of the function that it gets:

```ml
fn each[E](items: Array[i32], step: fn(i32) -> Unit does E) -> Unit does E {
  for item in items { step(item) }
}

fn sum(items: Array[i32]) -> i32 {
  let mut sum = 0
  each(items, fn(item) { sum += item })
  sum
}
```

If the function belongs to somebody else, write a `for` loop. If the closure only reads the variable, copy the value first, as in `let now = sum`, and use `now` in it.

## MOD-23: A Test Uses an Effect
Wrong:

<!-- with
import std/system/files (FileError, Files)
fn first_name() -> String does Files, Fail[FileError] {
  Files.read_text("names.txt")?.lines().first().unwrap_or("nobody")
}
-->
<!-- wrong: MOD-23 -->
```ml
test "the first name is found" {
  assert(first_name()? == "Ada")
}
```

A test reaches nothing outside of the program, so that it gives the same result everywhere. Put a handler around the code. The library has one for each of its effects:

<!-- with
import std/system/files (FileError, Files)
fn first_name() -> String does Files, Fail[FileError] {
  Files.read_text("names.txt")?.lines().first().unwrap_or("nobody")
}
-->
```ml
test "the first name is found" {
  with files.in_memory(contents: [("names.txt", "Ada\nBen\n")])
  assert(first_name()? == "Ada")
}
```

## TYP-15: Another Type Is Needed Here
Wrong:

<!-- wrong: TYP-15 -->
```ml

fn greeting(names: Map[i32, String], id: i32) -> String {
  "Hello, ${names.get(id).unwrap_or("you")}!"
}

fn city(cities: Map[i32, String], id: i32) -> String {
  cities.get(id)
}
```

`get` gives an `Option`, because there may be nothing. The function promises a `String`. Say what to do when it is missing, or give the `Option` to whoever calls:

```ml

fn city(cities: Map[i32, String], id: i32) -> String {
  cities.get(id).unwrap_or("nowhere")
}

fn maybe_city(cities: Map[i32, String], id: i32) -> Option[String] {
  cities.get(id)
}
```

A call that can fail gives a `Result` in the same way, and `?` after it takes the value out: see [EFF-19](#eff-19-a-forgotten-).

## TYP-17: Two Types of Numbers
Wrong:

<!-- wrong: TYP-17 -->
```ml
fn average(sum: i32, prices: Array[i32]) -> i32 { sum / prices.len() }
```

Numbers are never converted on their own, because one may not fit the other type. A length is a `usize`:

```ml
fn average(sum: i32, prices: Array[i32]) -> Option[i32] {
  prices.len().try_to_i32().and_then(fn(count) sum.try_div(count))
}
```

## TYP-23: No `Eq`, or No `+`
Wrong:

<!-- wrong: TYP-23 -->
```ml
type Order = { id: i32 }

fn is_same(one: Order, other: Order) -> Bool = one == other
```

A type of yours can be compared, sorted, and shown only if it says so:

```ml
type Order = { id: i32 } deriving (Eq, Ord, Debug)

fn is_same(one: Order, other: Order) -> Bool = one == other
```

Texts are not joined with `+`. Write `"${first} ${last}"`, or `names.join(", ")`.

## TYP-20: A Type Does Not Offer What a Function Needs
Wrong:

<!-- wrong: TYP-20 -->
```ml
type Order = { id: i32 } deriving (Debug)

fn show(order: Order) -> Unit does Console { print_line(order) }
```

`print_line` writes what has a `Display`, a text for people. `Debug` is the text for developers. Use that one, or write the other:

```ml
type Order = { id: i32 } deriving (Debug)

impl Display for Order {
  fn display(self) -> String { "order ${self.id}" }
}

fn show(order: Order) -> Unit does Console {
  print_line(order)
  print_line(order.debug())
}
```

## MOD-24: There Is No Such Name
Wrong:

<!-- wrong: MOD-24 -->
```ml
fn is_late(end: Time) -> Bool does Clock {
  Clock.now() > end
}
```

A name is misspelled, or it comes from a module that the file does not import. The message says which line to add. Only the most common names need no import, such as `Option`, `Console`, and `print_line`:

```ml
import std/time (Clock, Time)

fn is_late(end: Time) -> Bool does Clock {
  Clock.now() > end
}
```

A variant stands alone only where its type is known. Elsewhere, write the type before it: `Method.Get`.

## MOD-08: An Import Does Not Fit
Wrong:

<!-- wrong: MOD-08 -->
```ml
import std/time
import std/time (Clock)

fn later() -> time.Time does Clock { Clock.now().plus(time.Duration.hours(1)) }
```

A module is imported once. The line with names brings the module as well, so it is enough:

```ml
import std/time (Clock)

fn later() -> time.Time does Clock { Clock.now().plus(time.Duration.hours(1)) }
```

If the message says that there is no such module, look at its first part: `std`, a package under `[dependencies]`, or a folder or file in `src/`.

## EXP-08: The Arguments Do Not Fit
Wrong:

<!-- wrong: EXP-08 -->
```ml
fn label(text: String, size: i32 = 12) -> String = "${text} ${size}"

fn small() -> String = label("tea", 8)
```

A call gives every parameter that has no default value, in their order. One that has a default value is given by its name:

```ml
fn label(text: String, size: i32 = 12) -> String = "${text} ${size}"

fn small() -> String = label("tea", size: 8)
```

## LEX-16: A Text Is Not Closed
Wrong:

<!-- wrong: LEX-16 -->
```ml
fn letter() -> String {
  "Dear Ada,
  the tea is ready."
}
```

A text in `"` ends on its line. One over several lines stands between `"""`. A line break in a short one is `\n`:

```ml
fn letter() -> String {
  """
  Dear Ada,
  the tea is ready.
  """
}

fn short_letter() -> String = "Dear Ada,\nthe tea is ready."
```

## GRM-21: Something Else Was Expected
Wrong:

<!-- wrong: GRM-21 -->
```ml
fn first(names: Array[String]) -> String {
  if names.is_empty() { "nobody" } else { names[0]
}

fn main() { print_line(first([])) }
```

The code stops making sense at the marked place, and the mistake is often a little before it. If the message is about `fn`, `type`, or the end of the file, a `}` is missing above:

```ml
fn first(names: Array[String]) -> String {
  if names.is_empty() { "nobody" } else { names[0] }
}
```

## MODE-05: A Function Cannot Be Kept
Wrong:

<!-- wrong: MODE-05 -->
```ml
fn negated(check: fn(i32) -> Bool) -> fn(i32) -> Bool = fn(number) !check(number)
```

A function that you are given can be called, and not returned, stored, or started as a task. Write `kept` before its type for that:

```ml
fn negated(check: kept fn(i32) -> Bool) -> fn(i32) -> Bool = fn(number) !check(number)
```
