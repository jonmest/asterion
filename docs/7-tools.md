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

## Do It Again After Each Change
`--watch` goes on after `ast check`, `ast run`, and `ast test`, and does the same again when you save a file:

```text
$ ast test shop --watch
changed: shop/src/cart.ast
12 tests passed before, and the change does not reach them
ok cart: a total
1 of 1 tests passed
waiting for a change, until Ctrl-C
```

A service that runs is asked to stop first, as with Ctrl-C, and then starts again. Of the tests, only those run whose code, or code that they call, is different, and those that did not pass. A page has `ast dev` instead, which also loads it again in the browser.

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
| `ast doc mkdir` | What does the same here under another name |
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

A line `/// also:` lists what people may call a function, a type, a variant, or an operation who know another language:

```ml
/// The amount without its first `count` cents.
/// also: subtract, minus
pub fn without(amount: i64, count: i64) -> i64 = amount - count
```

Nobody can call `subtract`, but the message about it then says that it is called `without` here, and `ast doc subtract` finds it.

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

## In the Editor
An editor that runs `ast lsp`, the **language server**, shows the errors and warnings of the package while you type, also in files that are not open and in other packages of the workspace that use what you change.

**It writes the imports.** Type the start of a name that the file does not import, and choose it:

```text
let price = Decim            Decimal          std/decimal
                             DecimalError     std/decimal
```

This adds `import std/decimal with Decimal`, or the name to the import of `std/decimal` that is there. A function comes with its module: `req` offers `http.request`. `json.` offers what `std/json` has before it is imported, and `order.` also the functions of traits that need an import, such as `encode`.

**It repairs mistakes.** Most messages that say what to write can do it. Put the cursor on the message and ask for the fixes, which are called code actions or quick fixes:

| The message | What the fix writes |
|---|---|
| `Clock` is not imported | `import std/clock with Clock` |
| The type of a function does not say an effect | `does Clock` after the result, with the import |
| A `match`, a `handle`, or a record is not complete | Each arm, clause, or field that is missing, with `todo()` to fill in |
| A call can fail, and its `Result` is needed | `try` before it, with parentheses if it needs them |
| `coutn`, or `drop`, which is called `skip` here | The right name |
| Two values of a type cannot be compared | `deriving (Eq)` after the type, also in another file |
| An import or a variable is not used | Takes the import away, one or all of them. The variable gets a `_` |

**It renames everything or nothing.** A new name reaches every use in all packages of the workspace: the clauses of `handle` for an operation, fields that are written as one name with a variable, and tests. The name of a module in an `import` renames its file as well, and a file that you move changes the imports. If other code would mean something else, or would have an error, nothing changes and the answer says where:

```text
`total` would then stand for something else in shop/src/main.ast:12
```

From an operation of an effect, "go to implementation" leads to the clauses that handle it.

| Editor | What to set up |
|---|---|
| VS Code | The extension in [`editors/vscode`](../editors/vscode) |
| Neovim | The lines below. `grn` renames, `gra` shows the fixes, `grr` the uses, and `gri` the clauses |
| Helix | The lines below in `languages.toml`. `space r` renames, and `space a` shows the fixes |

```lua
-- ~/.config/nvim/init.lua
vim.filetype.add({ extension = { ast = "asterion" } })
vim.lsp.config("asterion", {
  cmd = { "asterion", "lsp" },
  filetypes = { "asterion" },
  root_markers = { "asterion.toml" },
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
roots = ["asterion.toml"]
comment-token = "//"
indent = { tab-width = 2, unit = "  " }
language-servers = ["asterion"]
```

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
