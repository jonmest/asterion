# 0099 — Each Form Means One Thing

**Date:** 2026-12-30

**Status:** Decided by the owner. The order in which a pipeline and a gap work things out, and what a pipeline can have on its right, are proposed.

## Context
A form of the language should mean one thing, also where that thing is general. Three forms did not:

| Form | What it meant |
|---|---|
| `with` | The rest of the block goes to a call. Also: some fields of a record change. Also: these names come with an import |
| `_` in an expression | The place of the value before `\|>`, and an error anywhere else |
| `f(top)` | A call of `f` with one argument, but after `\|>` a call with two |

The last one is the worst. `most_requested(top)` after `|>` looked like every other call, and only somebody who knew the rule could count its arguments.

## Choice
- **`{ ..order, total: 5 }`** changes a record (`[EXP-23]`). `..` means "the rest" in patterns and lists already, and here it does too. The record comes first, because the fields after it take the place of its own.
- **`import std/time (Time, Clock)`** brings names (`[MOD-08]`). Other lists of names, as those of `deriving` and `does`, stand in parentheses too.
- **`with`** is only the statement that passes on the rest of its block (`[EXP-51]`).
- **`clamp(_, min: 0, max: 10)`** is a function that waits for its argument, everywhere (`[EXP-11]`).
- **`x |> f` is `f(x)`,** and on the right always stands a function (`[EXP-10]`). A gap makes one of a call with more arguments: `entries |> most_requested(_, top)`.

What an old form meant is clear, so its message shows the same code in the new one.

**The other arguments of a gap are worked out once, when the function is made.** `items.map(add(_, next()))` calls `next` once. A reader sees one call of `next` outside of any `fn`, and thinks of one call. For each element anew, there is a closure, and its `fn` says that the code runs later.

**A pipeline works out its left side first, and then the right one.** `f(y)(x)` does it the other way around, but nobody reads `x |> f(y)` from the right.

**A closure after `|>` stands in parentheses,** as one beside any operator does (`[GRM-12]`). Without them, `x |> fn(n) n + 1 |> print` would give `n + 1 |> print` to the closure.

## What we did not choose
- **`import std/time { Time }`.** A name and a `{` are a call with a block (`[EXP-50]`).
- **`import std/time.{Time}`.** One more sign that is used only here, and it does not look good.
- **Keeping `f(top)` after `|>`,** as Elixir and Gleam do. It is shorter by three characters, and means something else than everywhere else. Gleam looks at the type to find out whether `f(top)` gives a function. OCaml has what we chose: `x |> f` is `f x`, and the value goes to the last argument because functions there take one at a time. Ours take all of them at once, so the gap says which one is missing.
- **Several gaps in one call,** `add(_, _)`. That is `add`, or a closure whose names say which argument is which.
- **`_.name`** for a function that reads a field. It is a second meaning of `_`: here, it would be the value before a dot and not an argument.
- **Only a warning for the old forms.** Nobody has programs in Asterion yet.

## Costs
- A pipeline with a function of two arguments has a `_, ` more.
- Changing one field takes four signs, `{ .. , }`, where `with` was a word that could be read aloud.
- An import with many names takes a line for each, as every list in parentheses does. They filled the lines before.
- `paths.map(read)?` passes a failure of `read` on, but `paths.map(read(_, limit))` gives a `Result` for each path, because its closure has a call without a `?`. `fn(path) read(path, limit)?` passes it on, and the message for `read(_, limit)?` shows that.
