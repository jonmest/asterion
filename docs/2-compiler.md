# The Compiler

What happens to your code, step by step. Each step is its own small library, which Rust calls a **crate**, in `compiler/crates/`.

Every crate has a `README.md` that explains its own purpose, main parts, and tests, so you can
start with one crate without reading this whole guide. Keep it up to date when a change alters
those. The native runtime library has one too:
[`compiler/runtime/README.md`](../compiler/runtime/README.md).

```text
your text
   │  1. Read it           asterion-syntax
   ▼
syntax tree ───────────►   asterion-fmt: prints it again, neatly
   │  2. Find the names    asterion-resolve
   ▼
code with known names
   │  3. Find the types    asterion-check
   ▼
checked code
   │  4. Simplify it       asterion-compile
   ▼
Core ──────────────────►   asterion-js: turns it into JavaScript

messages from every step ►  asterion-render: shows them in the terminal
```

`asterion run` runs all steps, and then the program with Node. `asterion test` runs its tests instead. `asterion build` writes the JavaScript into the folder `dist`, where a page can load it, and a file `build.json` that says what went into the build and what the program can do. `asterion dev` builds a page, serves it, and builds it again after each change. `asterion lsp` is the language server, which shows the messages, types, and declarations in an editor, and offers names while code is typed. `asterion new` and `asterion init` make a new package. `asterion fmt` formats code, `asterion audit` lists what the dependencies of a program can do and whether the program reaches their foreign code, `asterion publish --check` and `asterion update` compare two states of a package, and `asterion api describe` writes what another program sees of the APIs of a package, which `asterion api check` compares with the accepted ones in `api.lock`, and `asterion api accept` writes there. The commands for packages are in `asterion-cli`, which also reads `asterion.toml` and fetches dependencies.

We will follow this line through the steps:

```ml
fn double(x: i32) -> i32 { x * 2 }
```

## Step 1: Read the Text
**Crate:** `asterion-syntax`. **In:** text. **Out:** a syntax tree.

First, the **lexer** cuts the text into small pieces, called tokens: `fn`, `double`, `(`, `x`, `:`, and so on.

Then the **parser** puts them into a tree that shows what belongs together. For `x * 2`, it looks like this:

```text
BinaryExpr
  NameExpr  "x"
  Star      "*"
  Literal   "2"
```

This step does not know what `x` is. It also accepts `x * "hello"`, because that is written correctly, even if it makes no sense.

The tree contains everything, including spaces and comments. The formatter needs that, because it must not lose your comments. If something is missing, the parser reports it, skips a little, and goes on, so that you see all mistakes at once.

**Start reading at:** `lexer/lex.rs`, then `grammar/expressions.rs`. Every function there reads one thing, such as a call.

## Step 2: Find the Names
**Crate:** `asterion-resolve`. **In:** the trees of all files. **Out:** the same code, but every name points to what it means.

A name can mean many things. This step decides:

| In the text | What it is |
|---|---|
| `x` | variable number 0 of this function |
| `double` | the function `double` in this file |
| `i32` | the built-in number type |

It works in three rounds:
1. **What does each file declare?** A list of functions and types, without looking inside (`modules/item_tree.rs`).
2. **What does each declaration look like from outside?** Parameters and result (`signature.rs`).
3. **What is inside?** The code itself (`code/body.rs`, `code/expressions.rs`).

Looking at the outside first means that functions can be in any order. It also means that a change inside of one function never affects the others.

Mistakes found here:

```text
[MOD-24] there is no name called `sidee` here (did you mean `side`?)
```

**Start reading at:** `modules/names.rs`. It answers the question "what does this name mean here?".

## Step 3: Find the Types
**Crate:** `asterion-check`. **In:** code with known names. **Out:** the type of every part, or messages.

For `x * 2`, it notes:

| Part | Type | Why |
|---|---|---|
| `x` | `i32` | the parameter says so |
| `2` | `i32` | both sides of `*` need the same type |
| `x * 2` | `i32` | the result of `*` has the type of its sides |

The result has to be an `i32`, and it is. Done.

You rarely have to write types inside of functions, because the checker finds them out. If it does not know one yet, it writes down a question mark and goes on. In `let a = None`, it knows only "an `Option` of something". Later code answers the question, or the checker asks you to write the type.

This step also checks that a `match` covers every case:

```text
[EXP-15] this `match` does not cover `Square(_)`
```

| Folder | What is in it |
|---|---|
| `code/` | How each kind of code is checked, such as calls and operators |
| `types/` | Types, and how they are compared, read, and shown |
| `matches/` | Whether a `match` covers every case |
| `traits/` | Which types implement a trait, and how |
| `program/` | What can only be seen by looking at all declarations together |

**Start reading at:** `code/expressions.rs`. There is one function for each kind of code. `types/unify.rs` is the part with the question marks, and `matches/usefulness.rs` finds forgotten cases. Those two are the hardest files in the project.

## Step 4: Turn It Into Core
**Crate:** `asterion-compile`. **In:** checked code. **Out:** the program in Core.

**Core** is a smaller form of Asterion, defined in `asterion-core`. Several ways to write something become one. Our function looks like this:

```text
fn double(#0 x: i32) i32.multiply(#0, 2i32)
```

An `if` becomes a `match` with the cases `true` and `false`, and so do `&&` and `||`. Every calculation says which type of number it uses.

Before a target gets the program, everything that it never uses is removed (`asterion-core/src/used.rs`). Otherwise, every program would contain the whole prelude. Changes of arrays that only one variable can reach, directly, in a field of its record, or in a field of a record in its array, are marked, so that a target can make them in place (`asterion-core/src/in_place.rs`, [decision 0022](../design/decisions/0022-arrays-changed-in-place.md)).

This crate also runs all the steps before it. Code that cannot become Core yet is reported in `code/unsupported.rs`.

The standard library goes through these steps once, as a `Library` that each compilation gets (`project/library.rs`). Only the code of the program goes through them each time: `asterion dev` builds again in a fraction of the time, and a test that compiles many programs shares one `Library`. Two things in a program can change what the checker finds out about the standard library: a trait with a function that has the name of one in a trait of the standard library, and an implementation of a trait of the standard library for a type that is not the program's own, which is an error anyway. The standard library is then checked again together with the program (`project/reuse.rs`), so that the result is always the one that compiling everything at once gives.

**Start reading at:** `asterion-core/src/tree.rs`, then `code/expressions.rs`.

## Step 5: Turn It Into JavaScript
**Crate:** `asterion-js`. **In:** Core. **Out:** JavaScript.

```js
function $double(x) {
  return $.i32(x * 2);
}
```

`$.i32` checks that the result fits the type. It is one of the functions of the **runtime**, `runtime.js`. The runtime is in parts, such as `numbers`, `arrays`, and `tasks`, and each starts with a line `// part: <name> needs: <parts>`. A program gets only the parts whose names it uses as `$.name`, with the parts that they need, and without the comments (`PKG-23`). A test checks that each part names every part whose names it uses.

A function with effects gets the **handlers** for them as a last parameter. A handler is an object with one function for each operation:

```js
function $check(number, $handlers) {
  if (number < 0) {
    return $handlers["Fail[i32]"].raise(number);
  } else {
    return number;
  }
}
```

A `handle` creates handlers, and so does `try`. This is `handle code() { Ask.ask(x) => resume(x * 10) }`:

```js
$.handle(
  ($stop, $pause) => [
    {
      ask: (x) => {
        return $.i32(x * 10);
      },
    },
  ],
  (handler) => code({ "Ask": handler }),
)
```

What a clause returns is the answer. A clause without `resume` calls `$stop` instead, which leaves the code in the `handle`. A clause that does something after `resume` is written with `$pause`. It becomes a **generator**, and continues when the code in the `handle` is done.

The handlers for the effects of `main` are part of `runtime.js`. The last line of a program passes them on, so `Console.print_line("hello")` ends up in `console.log`:

```js
$.start(($fail) => $main({ "Console": $.system.Console }));
```

`$.start` also sets the exit code. A failure that reaches the end of `main` goes to `$fail`.

If the code stops, JavaScript must still run what `defer` prepared. A block with `defer` keeps a list of functions, and calls them in `finally`. This is `{ defer close(); read() }`:

```js
const deferred = [];
try {
  deferred.push(() => $close());
  return $read();
} finally {
  $.cleanUp(deferred);
}
```

Code that waits is compiled to a **generator**, a JavaScript function that can stop in the middle and go on later.
A function whose effects include `Async` becomes a generator, and the runtime continues it; every other function remains an ordinary function.
A function with a row variable, such as `map`, is compiled both ways, and each call uses the version that fits.
A `handle` or `try` around code that waits is a generator too, and `defer` becomes `finally`, so a task that is cancelled from outside still runs it.
Decision [0021](../design/decisions/0021-functions-that-wait-in-javascript.md) says why.

The system effects that wait, such as `Http`, `HttpServer`, `Net`, and `Async.sleep`, are handlers in `runtime.js` as well.
An operation of theirs is a generator that gives the runtime a **promise** of the platform, such as the one that `fetch` or `node:http` returns. The scheduler of the runtime runs other tasks meanwhile, and continues the task when the promise is done. Cancelling the task stops what the promise waits for.
The last line of a program builds the handlers from the effects that `main` names, and uses `$.startWaiting` instead of `$.start` when `main` waits.
`Http`, `HttpServer`, and `Net` always get the handlers that wait. `Files` and reading from `Console` get them only when `main` also names `Async`; otherwise they use functions of the platform that block until they are done.
The work under these handlers, such as HTTP itself, is the platform's: decision [0020](../design/decisions/0020-borrowed-code-under-the-library.md) says why.

A foreign function whose row has `Async` returns a promise in JavaScript, and becomes a generator in the same way (`[FFI-12]`). It hands its promise to the scheduler, which runs other tasks until the promise is settled, and then checks its value as any result of foreign code. So a page can wake the task that waits for the next click:

```ml
extern "js" from "./page.js" {
  fn next_click() -> i32 does IO, Async
}
```

An implementation of a **trait** becomes an object with its functions. A function with a bound, such as `fn print[T: Show](x: T)`, gets this object from its caller:

```js
const $impl_Show_for_Bool = {
  show: $impl_Show_for_Bool_show,
};

function $print($T$Show, x) {
  return $T$Show.show(x);
}
```

In Core, what the caller passes on is called **evidence**. The checker has already found it.

Decisions [0013](../design/decisions/0013-failures-in-javascript.md) and [0014](../design/decisions/0014-handlers-in-javascript.md) say why, and [0015](../design/decisions/0015-traits-in-javascript.md) is about traits.

This crate sees only Core. Machine code will start from Core as well, so nothing before it has to change. [Decision 0011](../design/decisions/0011-core-and-javascript.md) says more.

**Start reading at:** `code.rs`, then the files in `effects/`. `traits.rs` is about implementations.

## The Native Target
`asterion build`, `run`, and `test` take `--target native`. The program is then turned into machine code, and not into JavaScript. It starts from Core as well. Core becomes MIR, MIR gets its reference counts, and Cranelift writes the machine code. The result is joined to the runtime, a small program that is already built, and put in one executable for x86-64 Linux. `build` writes it to `dist/` next to the package, `run` starts it from a temporary file and ends with its exit code, and `test` does the same for the tests. [Decision 0029](../design/decisions/0029-the-native-spine.md) says why.

For example, `asterion run --target native <folder>`.

What MIR cannot turn into machine code yet, the compiler refuses with `not yet on the native target: ...` and the name of the thing. It never makes a program that does something else.

**The runtime.** `asterion` looks for it in the file that `ASTERION_RUNTIME` names, and otherwise for `asterion-start` in the folder of `asterion` itself. `just runtime` builds it, and puts it in `compiler/target/debug` and `compiler/target/release`. `just install` puts it next to the installed `asterion`.

**Switches for people who work on the compiler.**
- `ASTERION_CHECK_OBJECTS=1`: when the executable ends, the runtime says if a value is still alive and fails. `asterion test --target native` sets it for you. A value left alive means that a reference count is wrong. Any value except `0` turns it on.
- `ASTERION_DEBUG_CORE=1`: the compiler prints Core to the error stream before it goes on.
- `ASTERION_DEBUG_MIR=1`: the compiler prints MIR, with its reference counts, to the error stream.

**The list of programs.** `tests/native.txt` names the conformance programs that give the same output and the same exit code on both targets, with no value left alive. The test `native_programs_do_what_javascript_does` runs each of them on both. The ratchet `conformance files not on the native target` in `compiler/ratchet.toml` counts the files that are not in the list yet. It only goes down: add a file to the list when it works, then run `cargo xtask ratchet`.

**Two recipes.**
- `just random-native seed count` makes random programs, runs them on both targets, and compares what they print and how they end. This is differential testing. The same test runs in `just check` with 40 programs. A program that the native target refuses is counted as skipped.
- `just native-memory` runs the programs of `tests/native.txt` under valgrind. It stops with a message if valgrind is not installed.

## The Small Crates
| Crate | Job |
|---|---|
| [`asterion-span`](../compiler/crates/asterion-span/README.md) | Basics that all others share: numbers for files, names, and places |
| [`asterion-spec`](../compiler/crates/asterion-spec/README.md) | The text of every rule, generated from `design/spec/`. `asterion explain` prints it |
| [`asterion-diag`](../compiler/crates/asterion-diag/README.md) | What a message consists of: a rule, a place, a text, and hints |
| [`asterion-render`](../compiler/crates/asterion-render/README.md) | Shows messages in color, or as data for other programs |
| [`asterion-fmt`](../compiler/crates/asterion-fmt/README.md) | The formatter |
| [`asterion-lsp`](../compiler/crates/asterion-lsp/README.md) | The language server. It speaks the Language Server Protocol over the streams that `asterion lsp` gives it, and gets the files from there as well. After a change, it compiles the package again with `asterion_compile::analyze`, which also makes an `Index`: the type and the declaration at each place of the code, and what the program declares, which `Compilation::members`, `names`, and `variants` turn into the candidates of completion. Completion reads the text in the editor to find out what is asked, such as what can follow a dot, and answers from the latest analysis even if the text changed since, because a place before the change is the same place in both texts. Code before a dot that the analysis could not check, as in `model.title.`, where the dot has no name after it, is found in the analysis before, or in an analysis of the text without the dot. Signature help finds the function of a call among the same candidates. The sources of the standard library are written into the cache folder by `asterion-cli`, so that a jump to a declaration of the library lands in a file ([decision 0025](../design/decisions/0025-a-language-server.md)) |
| [`asterion-cli`](../compiler/crates/asterion-cli/README.md) | The `asterion` command |
| [`xtask`](../compiler/crates/xtask/README.md) | Our own checks of the repository. It is not part of the compiler |

## Three Habits You Will See Everywhere
**Numbers instead of links.** A tree is stored as a list, and its parts refer to each other by their position in the list. `ExprId` is such a number. This is fast, and easy in Rust.

**Keep going after a mistake.** Code that cannot be understood is marked as an error, and the other steps ignore it. One mistake should give one message.

**No surprises.** The steps never read files, look at the clock, or keep hidden state. The same input always gives the same output.

## If You Have Half an Hour
Read these files, in this order:
1. `asterion-syntax/src/lexer/lex.rs`
2. `asterion-syntax/src/grammar/control.rs`: `if`, `match`, and loops
3. `asterion-resolve/src/code/tree.rs`: what code looks like after step 2
4. `asterion-resolve/src/modules/names.rs`
5. `asterion-check/src/code/operators.rs`: how `+` and `==` are checked
6. `asterion-check/tests/cases/*.txt`: wrong programs. The message for each is in `tests/it/snapshots/`
