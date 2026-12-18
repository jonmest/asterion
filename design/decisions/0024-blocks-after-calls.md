# 0024 — Blocks after calls

**Date:** 2026-12-18

## Context
Many functions take a function without parameters as their last argument: `async.alone(lock, fn() { ... })`, `async.timeout(limit, fn() { ... })`, `s.spawn(fn() { ... })`, and `unwrap_or_else`. Pages are to be written as code that emits elements through an effect, where every element takes the code of its children:

```ml
div(fn() {
  class("add-form")
  h2(fn() { text("New note") })
})
```

`fn() {` and `})` are noise there, and the closing brackets pile up at the end.

## Choice
A block after a call is its last argument, as a closure without parameters (`[EXP-50]`):

```ml
div {
  class("add-form")
  h2 { text("New note") }
}
async.alone(lock) { save(count + 1) }
```

- **It is only a way to write a closure.** The parser keeps the block where it is written, and the resolver turns it into an ordinary argument. Everything after that sees a call with a closure.
- **Without other arguments, there are no parentheses.** `f() { ... }` is an error, so that there is one way to write it.
- **Only after a lower-case name or a call.** `Name { ... }` stays a record.
- **Never in a header.** Between `if`, `while`, `match`, `handle`, or `in` and their `{`, the `{` belongs to them, as it already does for records (`[GRM-13]`). Rust has the same rule for records, Swift for blocks after calls. All code in the repository has the same tree as before.
- **On the same line.** A `{` at the start of a line begins a statement, as before.
- **No `return`, `break`, or `continue`.** The block looks like part of the function around it, so `return` would look as if it left that function. It is an error instead, which leaves room to decide later.

## What we did not choose
- **Parameters before the block, as in `items.each { item -> ... }` or `list(items) fn(item) { ... }`.** No program needs it yet, and `items.each(fn(item) { ... })` already reads well.
- **`return` that leaves the function around the block, as in Kotlin.** It needs functions whose closures cannot be kept, and every backend has to support it.
- **Several blocks after one call.** Nothing needs it.

## Costs
- `name { ... }` at the start of a line is a call, which a reader may take for a record with a lower-case name. The error for fields in such a block says so.
- Two ways to pass a closure without parameters: in the parentheses, and after them. The formatter keeps the one that is written.

## Reconsider if
- People expect `return` in a block to leave the function around it.
