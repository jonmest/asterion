# Functions that cannot stop the program

This page is the companion of [`4-library.md`](4-library.md), which lists every type and function of the standard library. It explains which functions stop the whole program, which message they print, and which function to call when a value comes from outside.

## Panic is a bug

A **panic** means that the program has a bug. It ends the whole program with exit code 101 and cannot be caught (`[MODE-26]`). In the function of a route of `http.serve`, it ends only that request, with status 500 (`[PRG-100]`). Only a test can expect one, with `assert_panics` of `std/testing` (`[MOD-30]`); the compiler refuses `assert_panics` in a program. When the program ends, the code that panicked runs none of its pending `defer` expressions; other tasks run theirs before, for at most 5 seconds (`[EFF-35]`). A request runs all of its own.

A failure is different: `Fail` is in the type of a function, whoever calls it gets a `Result`, and the program goes on. When a value comes from outside, such as a command-line argument, a file, a request, or a text that a person typed, check it before use. A value that is zero, too large, or outside an array must become `None` or `Err`, not a panic. The functions whose names begin with `try_`, `get`, and the functions that return an `Option` do that.

A panic of code that the program wrote prints its message, and then the file and line of the expression, as `main.ast:1`. A function of the standard library that stops the program for its caller gives the line of the call. `+ place` in the table below means that line.

## What can stop the program

| What panics | Message | Function to call for a value from outside |
|---|---|---|
| `a / b` or `a % b` of an integer type with `b == 0` | `division by zero` + place | `try_div(value, other) -> Option[T]` and `try_rem(value, other) -> Option[T]` on every integer type. Floating-point division does not panic: it gives `Infinity` or `NaN` |
| `MIN / -1` of a signed integer type | `the result is too large or too small for \`i32\`, which goes from -2147483648 to 2147483647` + place | `try_div` gives `None`. `MIN % -1` gives 0 and does not panic |
| `a + b`, `a - b`, or `a * b` that overflows an integer type, also `0 - 1` of `usize` | `the result is too large or too small for \`i32\`, which goes from -2147483648 to 2147483647` + place | `try_add`, `try_sub`, `try_mul` give `Option[T]`; `saturating_add`, `saturating_sub`, `saturating_mul` and `wrapping_add`, `wrapping_sub`, `wrapping_mul` give `T`, on every integer type |
| `-a` on the smallest value of a signed integer type | `the result is too large or too small for \`i32\`, which goes from -2147483648 to 2147483647` + place | `T.try_sub(0, value) -> Option[T]`; `saturating_sub` and `wrapping_sub` the same way |
| `abs(value)` on the smallest value of a signed integer type | `the result is too large or too small for \`i32\`, which goes from -2147483648 to 2147483647` + place | `if value < 0 { T.try_sub(0, value) } else { Some(value) }` |
| `pow(value, exponent)` whose result does not fit | `the result is too large or too small for \`i32\`, which goes from -2147483648 to 2147483647` + place | `try_pow(value, exponent: u32) -> Option[T]` on every integer type |
| `shift_left(value, count)` or `shift_right(value, count)` when `count` is at least the width of the type | `cannot shift an \`i32\` by 32 bits` (with the type and width of the value) + place | `try_shift_left(value, count: usize) -> Option[T]` and `try_shift_right(value, count: usize) -> Option[T]` on every integer type |
| `clamp(value, low, high)` when `low > high` | `` `low` of `clamp` is 3, which is larger than `high`, 1 `` + place | `try_clamp(value, low, high) -> Option[T]` on every integer type, `f32`, and `f64` |
| `Duration.seconds(count)`, and `micros`, `millis`, `minutes`, `hours`, `days`, and `duration.times(count)`, with a negative number or a result that does not fit | `` a length of time cannot be negative, and this is -1: to go back in time, write `time.minus(duration)` ``, or `a length of time is too long` | `duration"1s".try_times(count) -> Option[Duration]` |
| `Duration - Duration` when the second one is longer | `a longer length of time was taken from a shorter one` | `duration.try_sub(other) -> Option[Duration]`, or `later.since(earlier)` for two moments, which is zero then |
| `time.plus(duration)`, `time.minus(duration)`, or `Duration + Duration` when the result does not fit | `the moment is out of range`, or `the sum of two lengths of time is too long` | `time.try_plus(duration) -> Option[Time]`, `time.try_minus(duration) -> Option[Time]`, and `duration.try_add(other) -> Option[Duration]` |
| `Time.from_unix_seconds(seconds)` and `Time.from_unix_millis(millis)` more than 292,277 years from 1970 | `the moment is out of range` | `Time.try_from_unix_seconds(seconds) -> Option[Time]`, and the same for `millis` |
| `duration.divided_by(count)` when `count` is 0 or negative, and `duration.round(unit)` when `unit` is 0 | `a length of time cannot be divided by 0`, or `a length of time cannot be rounded to multiples of 0` | None: check the number |
| Writing or reading with a pattern that does not fit, such as a date with `${Hour}` | the message says what is missing | None: a pattern is a part of the program |
| `date.plus_days(count)`, `plus_months`, and `plus_years` more than 292,277 years from 1970 | `the date is out of range` | A look at `count` before it, if it is from outside |
| `sum()`, `product()`, or a `fold` with `+` that overflows | `the result is too large or too small for \`i32\`, which goes from -2147483648 to 2147483647` + place | A `fold` with `try_add` or `try_mul` |
| `to_i32()` and the other conversions to whole numbers, if the number does not fit | `300 cannot be converted to \`u8\`, which goes from 0 to 255` + place | `try_to_i32() -> Option[i32]` and the others like it |
| `to_base(base)` or `T.parse_base(text, base)` with a base that is not from 2 to 36 | `1 is not a base for numbers, which goes from 2 to 36` + place | None: the base is written in the code |
| `T.from_u64(number)` of a number that `T` does not have | `300 is larger than 255, the largest number of its type` + place | `number.try_to_u8() -> Option[u8]` and the others like it, for a type that is known |
| `range.len()` of more numbers than a `usize` can say, which only a range of `i64` or `u64` can have | `18446744073709551615 cannot be converted to \`usize\`, which goes from 0 to 9007199254740991` + place | None: ask for `first()` and `last()` |
| `modulo(divisor)` of an integer type with `divisor == 0` | `division by zero` + place | `try_rem` gives `None` for the same divisor |
| `items[i]` where `i` is not a position in the array | `there is no element at position 5 in an array with 3 elements` + place | `items.get(position) -> Option[T]`, `items.first()`, `items.last()` |
| `items[i] = item` or `items.set(position, item)` where the position is not in the array | the same | Compare the position with `items.len()` first |
| `items.slice(from, to)` when `from > to` | `cannot slice from 3 to 2, which is before it` + place | Compare them first, or `items.take(to).skip(from)`, which gives fewer elements |
| `items.slice(from, to)` when `to` is larger than the length | `cannot slice to 5: the array has 3 elements` + place | Compare them first, or `items.take(to).skip(from)`, which gives fewer elements |
| `items.insert(position, item)` where `position` is larger than the length | `cannot insert at position 5 in an array with 3 elements` + place | Compare the position with `items.len()` first |
| `items.remove(position)` where the position is not in the array | `there is no element at position 5 in an array with 3 elements` + place | Compare the position with `items.len()` first |
| `push`, `concat`, `Array.repeat(item, count)`, and all others that make an array of more elements than the target can hold, about 268 million on the native target | `the array is too large` | Compare the count with a limit first |
| `take`, `skip`, `zip`, `enumerate`, ranges, and `Map` or `Set` lookups | none: they stop at the length, give an empty array, or give `Option` | no check is needed |
| `text.split(separator)`, `text.split_once(separator)`, or `text.split_last(separator)` with an empty separator | `text cannot be split at an empty separator` + place | Ask `separator.is_empty()` first |
| `text.replace(part, new)` with an empty `part`, or when the result is too long | `text cannot be replaced at an empty part` + place, or `the text is too long` | Ask `part.is_empty()` first |
| `text.repeat(count)` when the result is too long for the target | `the text is too long` | Compare the count with a limit first |
| `text.pad_start(count, fill: fill)` or `text.pad_end(count, fill: fill)` when the result is too long for the target | `the text is too long` | Compare the count with a limit first |
| `parts.join(separator)` when the result is too long for the target | `the text is too long` | No checked join; it needs parts whose total is too large for the target |
| Interpolating `"${...}"` until the text is too long | `the text is too long` | No function; it is an operator |
| `option.expect(message)` or `result.expect(message)` | `message`, for a `Result` with the error after it + place | For `Option`: `unwrap_or`, `unwrap_or_else`, `ok_or`, or `match`. For `Result`: `?`, `unwrap_or`, `unwrap_or_else`, `ok_or`, `ok`, or `match` |
| `assert(condition)` or `assert(a == b)` that does not hold | `an assertion failed` + place (and the two values for `==`) | None: an assertion checks a bug, not input |
| `panic(message)` | `message` + place | None: a panic is for a bug |
| `random.between(low, high)` when `low > high` | `there is no number from 5 to 1` + place | Compare them first |
| `random.text(length, characters)` with empty `characters` | `there are no characters to pick from` + place | Ask `characters.is_empty()` first |
| `random.pick(items)` | none: it gives `Option` | no check is needed |
| `task.wait()` for a task that `task.cancel()` stopped, or that ended with its own scope without a result | `waited for a task that was cancelled`, or `that failed` | None: the program cancelled the task itself, or the task belongs to another scope. Send what is needed through a channel |
| `async.map(items, parallel: 0, change: change)`, `async.each` with the same, and `async.first([])` | `` `parallel` of `async.map` has to be at least 1 ``, `` `async.first` needs at least one function in its array `` | None: check the number or the array |
| `Lock.new(at_most: 0)`, `scope.channel(0)`, `publisher.subscribe(0)`, `async.retry(tries: 0)`, and `Rate.new` or `Cache.new` with a number of 0 | the message says what is needed at least | None: check the number |
| `lock.run` or `lock.run_now` inside of the same lock | `this task already has this lock, so it would wait for itself forever` | None: the task would wait for itself. A function that needs the lock says so in its comment, and does not take it |
| A second loop through the body of an answer or of a request, or through a `Feed` of another service, after the first one has ended | `it comes only once` with what to do | None: put into an array what is needed twice. The stream of a file or of a query begins again |
| `stream.chunks(0)`, `bytes.lines(most_bytes: 0)`, and `files.parts(path, size: 0)` | the message says what is needed at least | None: check the number |
| Running out of array space, memory, random bytes from the system, or stack | `the array is too large`, `there is no memory left`, `the program ran out of memory`, `too many tasks run or wait at the same time...`, `cannot get random bytes...`, `the program ran out of stack: ...` | No function can prevent these; bound the input and recursion (`[EXP-48]`). JSON reading has a depth limit of 128 (`[TYP-42]`) |
| Using a `Files` handle after it ended, closing it twice, or calling `stream_answer` for a request that is answered already | the message says which use is a panic | None: these are bugs in the program's own use of a handle that it made |
| A value from foreign code whose form does not match its type | a mismatch is a panic (`[FFI-02]`) | Read it with a type that implements `Decode`, which fails with `Fail[DecodeError]` instead |

## Examples

A division with a divisor from outside. `Env.arguments().first()` gives the first command-line argument. With `4`, the program prints `100 / 4 = 25`; with `0`, it prints `cannot divide 100 by 0` instead of stopping the program:

```ml
import std/system/env (Env)

fn main() {
  let text = Env.arguments().first().unwrap_or("0")
  let divisor = i32.parse(text).unwrap_or(0)
  match i32.try_div(100, divisor) {
    Some(value) => print_line("100 / ${divisor} = ${value}")
    None => print_line("cannot divide 100 by ${divisor}")
  }
}
```

A position in an array from outside. With `1`, the program prints `20`; with `5`, it prints `no item at position 5`:

```ml
import std/system/env (Env)

fn main() {
  let items = [10, 20, 30]
  let text = Env.arguments().first().unwrap_or("0")
  let position = usize.parse(text).unwrap_or(0)
  match items.get(position) {
    Some(item) => print_line("${item}")
    None => print_line("no item at position ${position}")
  }
}
```

A separator for a text function. With `,`, the program prints `["a", "b", "c"]`; with an empty separator, it prints `the separator cannot be empty`:

```ml
import std/system/env (Env)

fn main() {
  let text = "a,b,c"
  let separator = Env.arguments().first().unwrap_or(",")
  if separator.is_empty() {
    print_line("the separator cannot be empty")
  } else {
    print_line(text.split(separator).debug())
  }
}
```

## The warnings

The compiler warns about two mistakes that it can see in the code itself: a division or remainder by the number `0` written in the code (`[TYP-64]`), and an array written in the code with a position that is not in it (`[EXP-52]`). Both are warnings and not errors, because the program is valid and a test can expect the panic. Here is a program that causes both, and the output of `asterion run main.ast`:

```ml
fn total(value: i32) -> i32 { value / 0 }

fn third() -> i32 { [1, 2, 3][3] }

fn main() {}
```

```text
warning[TYP-64]: this divides by zero, so it always stops the program
 --> main.ast:1:31
  |
1 | fn total(value: i32) -> i32 { value / 0 }
  |                               ^^^^^^^^^
  |
  = note: `try_div` gives `None` for a divisor of zero
  = see: asterion doc TYP-64

warning[EXP-52]: this array has 3 elements, so there is no element at position 3
 --> main.ast:3:21
  |
3 | fn third() -> i32 { [1, 2, 3][3] }
  |                     ^^^^^^^^^^^^
  |
  = note: `get(3)` gives `None` for a position that is not in the array
  = see: asterion doc EXP-52
```

For a remainder, the note of `[TYP-64]` names `try_rem` instead. The warning for `[EXP-52]` uses the number of elements of the array and the position that was written.

## A value from outside

A third warning, `[TYP-65]`, is about values that come from outside the program: a request, a command-line argument, an environment variable, a file, the network, the standard input, or the answer of another server. When such a value goes into a divisor, a position in an array, or an argument of a function in the table above, and can be one that panics there, any user can stop the whole program, and any request gets an error instead of an answer. The compiler follows the value through variables, fields, arithmetic, and the functions of the program, and works out which numbers it can still be. So a check helps only if it excludes the wrong ones: `if count != 0`, `count > 0`, `0 =>` in a `match`, and `count.max(1)` do for a divisor, and `if position < items.len()` for a position. The function that gives `None` always does. Here is a program that divides by its first argument, and the output of `asterion run main.ast -- 0`:

```ml
import std/system/env (Env)

fn main() {
  let text = Env.arguments().first().unwrap_or("1")
  let count = i32.parse(text).unwrap_or(1)
  print_line("${120 / count}")
}
```

```text
warning[TYP-65]: a command-line argument can stop the program here
 --> main.ast:6:17
  |
6 |   print_line("${120 / count}")
  |                 ^^^^^^^^^^^
  |                       ----- `count` comes from a command-line argument and can be 0
  |
  = note: `try_div` gives `None` instead
  = see: asterion doc TYP-65

panic: division by zero
  main.ast:6
```

A check that does not help is no check. This one divides by 0 as well, and the warning says so:

```ml
import std/system/env (Env)

fn main() {
  let text = Env.arguments().first().unwrap_or("1")
  let libraries = i32.parse(text).unwrap_or(1)
  if libraries == 1 { return print_line("one library") }
  print_line("${1000 / libraries} programs for each library")
}
```

```text
warning[TYP-65]: a command-line argument can stop the program here
 --> main.ast:7:17
  |
7 |   print_line("${1000 / libraries} programs for each library")
  |                 ^^^^^^^^^^^^^^^^
  |                        --------- `libraries` comes from a command-line argument and can be 0
  |
  = note: it is compared before this, but that does not rule this case out
  = note: `try_div` gives `None` instead
  = see: asterion doc TYP-65
```

If the program compares the value with something that is not written in the code, such as a setting, or asks a function that the compiler does not know, it says nothing, because nobody can tell what that means. The rule says which comparisons it judges: `asterion doc TYP-65`.

When the operation is in another function, the warning is at the operation, and a note names the call that brought the value there, such as the call of `average` in `answer`. In an editor, this warning takes the place of the quiet hint at the operation, and offers the same quick fix, such as the change of `a / b` to `a.try_div(b)`.
