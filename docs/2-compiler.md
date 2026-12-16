# The Compiler

What happens to your code, step by step. Each step is its own small library, which Rust calls a **crate**, in `compiler/crates/`.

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
checked code ──────────►   4. Turn it into Core, then JavaScript, not written yet

messages from every step ►  asterion-render: shows them in the terminal
```

So far, only `asterion fmt` and `asterion explain` can be used from the command line. Steps 2 and 3 work, but only their tests use them.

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
| `program/` | What can only be seen by looking at all declarations together |

**Start reading at:** `code/expressions.rs`. There is one function for each kind of code. `types/unify.rs` is the part with the question marks, and `matches/usefulness.rs` finds forgotten cases. Those two are the hardest files in the project.

## Step 4: Turn It Into Something That Runs
Not written yet. Checked code becomes **Core**, a smaller form of Asterion. Core becomes JavaScript first, and machine code later. [Decision 0010](../design/decisions/0010-javascript-first.md) says why.

## The Small Crates
| Crate | Job |
|---|---|
| `asterion-span` | Basics that all others share: numbers for files, names, and places |
| `asterion-spec` | The text of every rule, generated from `design/spec/`. `asterion explain` prints it |
| `asterion-diag` | What a message consists of: a rule, a place, a text, and hints |
| `asterion-render` | Shows messages in color, or as data for other programs |
| `asterion-fmt` | The formatter |
| `asterion-compile` | Runs all steps, and turns checked code into Core |
| `asterion-core` | Core, the smaller form of Asterion that every target starts from |
| `asterion-js` | Turns Core into JavaScript |
| `asterion-cli` | The `asterion` command |
| `xtask` | Our own checks of the repository. It is not part of the compiler |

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
