# Tools for Every Day

What `asterion` does while you write a program, besides running it. `ast` is a short name for it, and `ast --help` lists all commands. The exact rules are in [`design/spec/12-tools.md`](../design/spec/12-tools.md).

## See the Mistakes
`ast check` shows the errors and warnings of a program and its tests, and builds nothing. It takes a folder, a workspace, or one file:

```text
$ ast check shop
error[MOD-24]: there is no name called `pric` here
 --> shop/src/cart.ast:5:17
  |
5 |     sum = sum + pric
  |                 ^^^^
  |
  = note: did you mean `price`?
  = see: asterion explain MOD-24

1 error in 2 files
```

For a check of every change on a server, `ast check --deny-warnings` also fails if there is a warning, and `--json` writes each problem as a line of JSON.

## Work on a Running Program
`ast dev` runs a program and starts it again when you save a file. What the program gets comes after `--`:

```text
$ ast dev shop -- --port 8082
built in 0.31 s
shop is at http://127.0.0.1:8082
GET /cart 200

changed: shop/src/cart.ast
built in 0.12 s, started again
shop is at http://127.0.0.1:8082
```

- The old program answers until the new one is ready. It then ends as with Ctrl-C, so its `defer` expressions run, and the new one can use the same port. The time without an answer is a few hundredths of a second.
- A mistake shows its messages, and the old program goes on. A program that ends or fails is started again by the next change.
- If you only format a file or change a comment, and no line moves, it is the same program and goes on.
- You can type into the program, and Ctrl-C ends it and `ast dev`. Ctrl-\ shows what a service is waiting for.

For a page, `ast dev` shows its address and loads it again in the browser. In the folder of a page and its service (`ast new --app`), it does both.

## Check and Test Again After Each Change
`ast check` and `ast test` answer a question and end. With `--watch`, they do it again when you save a file:

```text
$ ast test shop --watch
changed: shop/src/cart.ast
12 tests passed before, and the change does not reach them
ok cart: a total
1 of 1 tests passed
waiting for a change, until Ctrl-C
```

Only the tests run whose code, or code that they call, is different, and those that did not pass.

## Read the Documentation
`ast doc` knows the standard library, the package in the current folder, and what it uses:

```text
$ ast doc array.partition
std/array

fn partition[T, E](
  items: local Array[T],
  condition: fn(T) -> Bool does E,
) -> (Array[T], Array[T]) does E

A pair of the elements for which `condition` is true and those for which it is false, each in
order.

    let (small, large) = [1, 9, 2].partition(fn(number) number < 5)
    assert(small == [1, 2])
    assert(large == [9])
```

| You write | You get |
|---|---|
| `ast doc` | All modules, with what each is for |
| `ast doc std/http`, `ast doc http` | A module, with everything in it |
| `ast doc list.map`, `ast doc Files.read` | A function, or an operation of an effect |
| `ast doc map` | A list of everything that is called `map` |
| `ast doc split text` | Everything with these words in its name or its comment |
| `ast doc --html` | A website with all of it in `dist/doc`, to open without a server |

To document your own code, write `///` above it, and at the top of a file, before an empty line, for the module. Code between `` ```ml `` and `` ``` `` is an **example**, and `ast test` runs it, so that it cannot become wrong:

```ml
/// The sum of the prices.
///
/// ```ml
/// import cart
///
/// assert(cart.total([1, 2]) == 3)
/// ```
pub fn total(prices: Array[i32]) -> i32 = prices.fold(0, fn(sum, price) sum + price)
```

An example has its own imports, because a reader copies all of it. What cannot run in a test, such as a call over the network, goes into a function in the example: then it is only compiled.

## Try a Few Lines
`ast run -` runs what you type or send to it. No `main` and no effects have to be written:

```text
$ ast run - <<'END'
import std/files
let names = files.read_text("names.txt").lines()
print_line("${names.len()} names, first ${names.first().unwrap_or("nobody")}")
END
3 names, first Ada
```

In the folder of a package, the lines can import its modules. Nothing is imported by itself: the message about a missing import says which line to add, and what works here works in a file too.

## See What the Tests Miss
`ast test --coverage` shows how many lines of each file the tests reach, and which ones they do not:

```text
$ ast test shop --coverage
ok cart: a total
1 of 1 tests passed

shop/src/cart.ast   91%  30 of 33  missed: 12, 40-41
shop/src/main.ast    0%  0 of 6  missed: 9-14
all files           76%  30 of 39
wrote shop/dist/lcov.info
```

`dist/lcov.info` has the same in the format **lcov**. Editors show it beside the code, and services compare it over time. This is for native programs: the tests of a page have no coverage.

## Let the Shell Complete
A line in the file that your shell reads when it starts makes the Tab key complete commands and options, for `asterion` and `ast`. `ast completions --help` has it for each shell; for bash it is this one in `~/.bashrc`:

```text
eval "$(asterion completions bash)"
```
