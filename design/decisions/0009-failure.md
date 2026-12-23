# 0009 — Failure Is `Fail`, and `try` Catches It

**Date:** 2026-12-16

**Status:** replaced by decision 0071. `Fail` is still the way to fail, and there is no `try` any more.

## Context
There were two ways to write a function that can fail: return a `Result`, or use the effect `Fail`. Our own examples mixed them. Catching a failure was also hard to read: `Result.catch(|| check(order))`.

## Choice
1. Functions that can fail use `Fail` (`[EFF-40]`). `Result` is for failures that are kept as a value.
2. `try check(order)` gives a `Result` (`[EFF-19]`). It replaces `Result.catch`.
3. `try` applies only to the call or block after it, so `try parse(text) == Err(Empty)` works without parentheses.

```text
let id = place(order)                        // a failure goes on to the caller
let answer = describe(try place(order))      // a failure is handled here
```

## What we did not choose
- **Always `Result`:** Functions such as `map` would need a second version for functions that can fail. With `Fail`, one version is enough.
- **A mark at every call that can fail,** as in Swift and Zig: It shows where a function may stop, but most lines of a program that talks to a database would have one.

## Costs
- A call does not show that it can fail. The type of the function around it does, and editors can show it at the call.
- Changing an error into another one needs parentheses: `(try load(id)).map_err(explain)?`.
- `try` is a new reserved word.

## Reconsider if
People are surprised by where their functions stop, or programs change errors all the time.
