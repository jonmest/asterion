# Tools for Every Day

What `asterion` does while you write a program, besides running it. `ast` is a short name for it, and `ast --help` lists all commands. The exact rules are in [`design/spec/12-tools.md`](../design/spec/12-tools.md).

## See the Mistakes
`ast check` shows the errors and warnings of a program and its tests, and builds nothing. It takes a folder, a workspace, or one file, and without any of them it is about the package that you are in, as every command:

<!-- in: compiler/crates/asterion-cli/tests/it/library/documents/mistake -->
```text
$ ast check shop
error[MOD-24]: there is no name called `pric` here
 --> shop/src/cart.ast:5:37
  |
5 |   for price in prices { sum = sum + pric }
  |                                     ^^^^
  |
  = note: did you mean `price`?
  = see: asterion doc MOD-24

1 error in 2 files
```

`--deny-warnings` also fails if there is a warning, and `--json` writes each problem as a line of JSON, for other programs.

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
12 tests were not run again: they passed before, and the change does not affect them
ok cart: a total
1 of 1 tests passed
waiting for a change, until Ctrl-C
```

Only the tests run whose code, or code that they call, is different, and those that did not pass. `ast test src/cart.ast` runs the tests of one file, and `--only total` those with this text in their module or name.

## Read the Documentation
`ast doc` knows the standard library, the package in the current folder, and what it uses:

<!-- in: examples/bill -->
```text
$ ast doc Array.partition
prelude

fn partition[T, E](
  items: local Array[T],
  condition: fn(T) -> Bool does E,
) -> (Array[T], Array[T]) does E

The elements for which `condition` is true, and the others.

    assert([1, 9, 2].partition(fn(number) number < 5) == ([1, 2], [9]))

Also known as `split_by`.
```

| You write | You get |
|---|---|
| `ast doc` | All modules, with what each is for |
| `ast doc std/net/http`, `ast doc http` | A module, with everything in it |
| `ast doc list.map`, `ast doc Files.read` | A function, or an operation of an effect |
| `ast doc map` | A list of everything that is called `map` |
| `ast doc mkdir` | What does the same here under another name |
| `ast doc split text` | Everything with these words in its name or its comment |
| `ast doc EFF-06` | The rule that a message names, with a wrong and a right program for the most common ones |
| `ast doc --html` | A website with all of it in `dist/doc`, to open without a server |

To document your own code, write `///` above it, and at the top of a file, before an empty line, for the module. Code between `` ```ml `` and `` ``` `` is an **example**, and `ast test` runs it, so that it cannot become wrong:

<!-- from: compiler/crates/asterion-cli/tests/it/library/documents/right/shop/src/cart.ast -->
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

A line `/// also:` lists what people may call a function, a type, a variant, or an operation who know another language:

<!-- from: compiler/crates/asterion-cli/tests/it/library/documents/right/amounts.ast -->
```ml
/// The amount without its first `count` cents.
/// also: subtract, minus
pub fn without(amount: i64, count: i64) -> i64 = amount - count
```

Nobody can call `subtract`, but the message about it then says that it is called `without` here, and `ast doc subtract` finds it.

## Try a Few Lines
`ast run -` runs what you type or send to it. No `main` and no effects have to be written:

<!-- in: compiler/crates/asterion-cli/tests/it/library/documents/right -->
```text
$ ast run - <<'END'
import std/system/files
let names = files.read_text("names.txt")?.lines()
print_line("${names.len()} names, first ${names.first().unwrap_or("nobody")}")
END
3 names, first Ada
```

In the folder of a package, the lines can import its modules. Nothing is imported by itself: the message about a missing import says which line to add, and what works here works in a file too.

## See What the Tests Miss
`ast test --coverage` shows how many lines of each file the tests reach, and which ones they do not:

<!-- in: compiler/crates/asterion-cli/tests/it/library/documents/right -->
```text
$ ast test shop --coverage
ok cart: sending a small order costs something
ok cart: example of `total`
2 of 2 tests passed

shop/src/cart.ast  100%  4 of 4
shop/src/main.ast    0%  0 of 1  missed: 3
all files           80%  4 of 5
wrote shop/dist/lcov.info
```

`dist/lcov.info` has the same in the format **lcov**. Editors show it beside the code, and services compare it over time. This is for native programs: the tests of a page have no coverage.

## Check Every Change on a Server
This file in a repository makes GitHub check each change. The package is in the folder of the repository, or that folder is a workspace:

```yaml
# .github/workflows/check.yml
name: check
on: [push, pull_request]
jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - run: curl -fsSLO https://github.com/jonmest/asterion/releases/download/v0.1.0/install.sh
      - run: sh install.sh --version 0.1.0
      - run: echo "$HOME/.local/bin" >> "$GITHUB_PATH"
      - run: asterion fmt --check
      - run: asterion check --deny-warnings
      - run: asterion test
      - run: asterion build
```

Each command ends with another exit code than 0 if something is wrong, and the check stops there. `asterion test --only <text>` does so too if no test has the text. A service can end with `asterion build --image`, which [Services](8-services.md) explains. Anywhere else than on GitHub, the same lines after `run:` do it.

The version is written out, so that a new one does not change what the check says. The package names it as well, in its `asterion.toml`: with `asterion = "0.1"`, another version says that it does not fit, before it shows a mistake that is none. There is no release of Asterion yet, so the lines with `install.sh` work only from 0.1.0 on.

## Step Through a Program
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

## In Your Editor
An editor that runs `ast lsp`, the **language server**, shows the errors and warnings of the package while you type, also in files that are not open and in other packages of the workspace that use what you change. It shows the type and the comment of what is under the cursor, goes to declarations, and formats. Declarations of the standard library are in files that you can read and walk through like your own. Your editor starts it.

**It writes the imports.** Type the start of a name that the file does not import, and choose it:

```text
let price = Decim            Decimal          std/core/decimal
```

This adds `import std/core/decimal (Decimal)`, or the name to the import of `std/core/decimal` that is there. A function comes with its module: `normali` offers `paths.normalize`. `json.` offers what `std/encoding/json` has before it is imported, and `order.` also the functions of traits that need an import, such as `encode`.

**It repairs mistakes.** Most messages that say what to write can do it. Put the cursor on the message and ask for the fixes, which are called code actions or quick fixes:

| The message | What the fix writes |
|---|---|
| `Clock` is not imported | `import std/time (Clock)` |
| The type of a function does not say an effect | `does Clock` after the result, with the import |
| A `match`, a `handle`, or a record is not complete | Each arm, clause, or field that is missing, with `todo()` to fill in |
| A call can fail, and its value is needed | `?` after it, and `Fail` in the type of the function if it is not there |
| `coutn`, or `drop`, which is called `skip` here | The right name |
| Two values of a type cannot be compared | `deriving (Eq)` after the type, also in another file |
| An import or a variable is not used | Takes the import away, one or all of them. The variable gets a `_` |

**It renames everything or nothing.** A new name reaches every use in all packages of the workspace: the clauses of `handle` for an operation, fields that are written as one name with a variable, and tests. The name of a module in an `import` renames its file as well, and a file that you move changes the imports. If other code would mean something else, or would have an error, nothing changes and the answer says where:

```text
`total` would then mean something else in shop/src/main.ast:12: choose another name
```

**It shows what the code does not say.** An editor can write it in grey beside the code: the type of a `let`, the effects of a function without `does`, and what each `with` handles:

```text
with log.to_standard_error                   handles Log
with postgres.database(url)?                 handles Database
with scope = async.scope
```

The last line has none, because `async.scope` handles nothing. These are called inlay hints. VS Code shows them unless `editor.inlayHints.enabled` is `off`, and Neovim after `vim.lsp.inlay_hint.enable(true)`.

From an operation of an effect, "go to implementation" leads to the clauses that handle it.

[`editors/`](../editors) also has what Neovim, Helix, and others need for colors.

| Editor | What to set up |
|---|---|
| VS Code | The extension, which is the file `asterion-vscode.vsix` of a [release](https://github.com/jonmest/asterion/releases): `code --install-extension asterion-vscode.vsix` |
| Neovim | The lines below. `grn` renames, `gra` shows the fixes, `grr` the uses, and `gri` the clauses |
| Helix | The lines below in `languages.toml`. `space r` renames, and `space a` shows the fixes |
| Zed | Nothing yet: Zed knows a new language only through an extension, and there is none for Asterion |

```lua
-- ~/.config/nvim/init.lua
vim.filetype.add({ extension = { ast = "asterion" } })
vim.lsp.config("asterion", {
  cmd = { "asterion", "lsp" },
  filetypes = { "asterion" },
  -- One server does all packages of a repository.
  root_markers = { ".git", "asterion.toml" },
})
vim.lsp.enable("asterion")
-- Offers names after each letter. Ctrl-Y chooses one, and writes its import.
vim.o.completeopt = "menuone,noinsert,popup"
vim.api.nvim_create_autocmd("LspAttach", {
  callback = function(event)
    local client = vim.lsp.get_client_by_id(event.data.client_id)
    local letters = "._abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"
    client.server_capabilities.completionProvider.triggerCharacters = vim.split(letters, "")
    vim.lsp.completion.enable(true, client.id, event.buf, { autotrigger = true })
  end,
})
```

```toml
# ~/.config/helix/languages.toml
[language-server.asterion]
command = "asterion"
args = ["lsp"]

[[language]]
name = "asterion"
scope = "source.asterion"
file-types = ["ast"]
roots = [".git", "asterion.toml"]
comment-token = "//"
indent = { tab-width = 2, unit = "  " }
language-servers = ["asterion"]
```

## Let the Shell Complete
A line in the file that your shell reads when it starts makes the Tab key complete commands and options, for `asterion` and `ast`. `ast completions --help` has it for each shell; for bash it is this one in `~/.bashrc`:

```text
eval "$(asterion completions bash)"
```
