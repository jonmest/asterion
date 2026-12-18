# 0017 — Closures with `fn`

**Date:** 2026-12-18

## Context
A closure was written between two `|`:

```text
items.map(|n| n * 2)
with_file("a.txt", Write, |file| file.write_text("one"))
with_bytes([zeros], || random.between(1, 6))
```

This had several problems:
- `|` already separates the variants of a type and the alternatives of a pattern. A closure was a third meaning.
- `||` for a closure without parameters is also the operator "or". More than a third of all closures in the tests, the examples, and the standard library had no parameters.
- The grammar needed three rules only for this form: a line that starts with `||` began a new statement, a line that starts with `|` began a closure outside of types and patterns, and alternatives in a parameter needed parentheses, because `|` ended the parameters.

## Choice
A closure is written with `fn`, like the type of a function:

```ml
items.map(fn(n) n * 2)
with_file("a.txt", Write, fn(file) file.write_text("one"))
with_bytes([zeros], fn() random.between(1, 6))

let add: fn(i32, i32) -> i32 = fn(a, b) a + b
```

- **The body is one expression or a block:** `fn(n) n * 2` and `fn(n) { let m = n * 2; m + 1 }`.
- **Types are written as in a declaration:** `fn(n: i32) -> i32 { n + 1 }`. With a result type, the body is a block.
- **One token tells a closure from a declaration.** A declaration has a name after `fn`, and a closure has `(`.
- **A parameter is a pattern**, and can now have alternatives without parentheses: `fn(Left(n) | Right(n)) n`.
- **`||` is only "or".** A line that starts with `||` continues the line before it, as a line that starts with `&&` does.
- **The form with `|` is gone.** It is an error, not a second way to write the same thing.

## What we did not choose
- **An arrow, as in `n => n * 2`.** Many people know it. But `=>` already separates the arms of `match` and the clauses of `handle`, so `x => y` inside an arm is hard to read, and `(a, b) => ...` looks like a tuple until the arrow.
- **A block after the call, as in `items.map { n -> n * 2 }`.** It reads well for functions that take one closure as their last argument. But a block after a call is unclear in `if f(x) { ... }` and `while`, so it needs rules of its own. A block without parameters after a call came later, with those rules ([0024](0024-blocks-after-calls.md)).

## Costs
- A short closure is two characters longer: `fn(n) n * 2` instead of `|n| n * 2`.
- A closure with a result type looks almost like a declaration: `fn(n: i32) -> i32 { n + 1 }`.
- People who know the form with `|` from other languages have to learn this one.

## Reconsider if
- Code with many short closures, such as long chains of `map` and `filter`, turns out to be hard to read.
