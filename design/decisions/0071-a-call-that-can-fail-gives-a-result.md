# 0071 — A Call That Can Fail Gives a `Result`

**Date:** 2026-12-22

**Status:** decided by the owner. It replaces decision 0009.

## Context
A function that can fail says so with the effect `Fail`. Until now, its call gave the plain value, a failure went on without a word, and `try f()` made a `Result` of it. People who know Rust or Go stumbled over this more than over anything else:

- They wrote `i32.parse(text).unwrap_or(0)` and `match load(id) { Ok(...) ... }`, as they know it, and got errors.
- `try i32.parse(text).unwrap_or(0)` took too much, so it had to be `(try i32.parse(text)).unwrap_or(0)`.
- Nothing in a line showed that the function can stop there. Decision 0009 named this as its first cost.

## Choice
`Fail` stays an effect, in signatures and in the compiled code. What changes is what a call means where it is written (`[EFF-19]`, `[EFF-18]`):

```ml
let text = Files.read_text(file)?                      // the failure goes on
let count = i32.parse(input).unwrap_or(0)              // a `Result`, used directly
let purchases = text.lines().map(purchase)?            // one `map` for both kinds of functions
let price = Decimal.parse(text).map_err(NotAnAmount)?  // an error made from the old one
let price = Decimal.parse(text).ok_or("no price")?     // another error in its place
```

- `f()?` costs what `f()` cost before: the compiler passes the failure on where it happens, and makes no `Result`.
- `map`, `transaction`, and all others stay one function for code that fails and code that does not. Rust needs `collect` after `map` for this.
- `try` is gone, and so are `or_fail` of `Option` and `Result`: `option.ok_or(error)?` and `result?` say the same.

## Questions that came with it
**A block after a call is an argument like every other.** `database.transaction { ... }?` has a `?` at its end if something in the block passes a failure on. The rule stays that one can see at each call whether a failure leaves it, and without the `?`, the `Result` of the whole is there to look at, which `place` in `examples/orders_database` does.

**A `with` has a `?` only if its function itself declares a `Fail`** (`[EXP-51]`). The rest of the block is an argument there too, but it does not look like one, and its failures are marked in the lines below. Otherwise one `?` at the end of `main` would ask for one at each `with` above it:

```ml
with log.to_standard_error(Info, ByTerminal)
with metrics.in_memory
with postgres.connect(url)?      // `connect` can fail
http.serve(address, routes())?
```

The signature of the function says which one it is, so nobody has to look at the rest. A `with` never gives a `Result`, because there is no place where one could look at it.

**Several calls at once are `attempt { ... }`** (`[EFF-49]`), a function of the prelude with one line of code. We tried other names on the places that need it. `catch { ... }` says what happens after a failure, and people expect code there that runs then. `result { ... }` is the name of nearly every second variable. `attempt` says that the block may end early, and nobody expects a second block after it.

**Two kinds of failure in one call** have no common `Result`, so the call has to have a `?`. Choosing one from the expected type, as `try` did, would let the other one go on without a mark. `attempt { f()? }?` catches one of them, and has a `?` for the other one.

**Whether a call can fail is known where it is written.** The type of a call depends on it, so it must not depend on code further down. A function value has its effects in its type, and a closure that a `let` names has them from its code.

**`Result` has `ok_or(error)`,** as `Option` has, for an error that takes the place of the old one. That was `(try f()).ok().or_fail(error)`. It has no `ok_or_else`: `map_err(fn(_) ...)` makes an error only after a failure already.

**A call that gives `Never` gives no `Result`.** There is no value to look at after `Fail.raise(error)`, and a `?` after it would say nothing.

## What we did not choose
- **To keep `try` and only to improve the messages.** People then learned the fix, but wrote the same mistake again.
- **`?` as a mark that may be left out.** A mark that can be missing says nothing.
- **Functions that return a `Result` instead of `Fail`.** `map` and all others would need a second version, as in Rust.
- **The same rule for blocks as for `with`.** Then `let saved = database.transaction { ... }` would pass a failure on, and nothing at this line would say so.

## Costs
- Code that talks to a database or to files has a `?` in most lines. Decision 0009 did not want this. It is what people know from Rust, and it shows where a function can stop.
- `return`, `break`, and `resume` could be in the code of a `try`, and cannot be in `attempt`, which is a function. The library had four of them in two places, and `handle` still allows them.
- A block of several nested calls that passes a failure on has one `?` at each closing bracket.
- `?` after a call and `?` after another `Result` are compiled in two ways, and a reader sees one.

## Reconsider if
- People put `attempt { ... }` around whole functions to avoid `?`.
- The rule for `with` surprises people who turn a `with` into a block or back.
