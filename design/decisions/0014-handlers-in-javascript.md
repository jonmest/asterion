# 0014 — Handlers in JavaScript

**Date:** 2026-12-17

## Context
A clause of a `handle` can do three things: continue the code with `resume`, stop it (`[EFF-13]`), or continue it and do something afterwards, as in `resume(x) + 1`. The last one is the hard one. The clause has to wait until the rest of the code is done, while that code still runs inside of the operation that it called.

`Fail` already has handlers (`0013-failures-in-javascript.md`). It is an effect like all others, so there should be one method for both.

## Choice
- A handler is an object with a function for each operation. Calling an operation calls that function. Functions get their handlers as decision 0013 says.
- If calling `resume` is the last thing that a clause does, its function returns the answer.
- A clause that does not call `resume` uses `throw`, as `Fail.raise` did before. Only its own `handle` catches that.
- A clause that does something after `resume` becomes a generator, which is a JavaScript function that can wait in the middle. It gives the answer and waits. When the code in the `handle` is done, the clauses that wait go on, the last one first. Each gets the result of the one before it.
- Only such clauses are generators. The code in the `handle`, and all functions that it calls, stay ordinary functions.
- `try` is a `handle` with one clause.

This works because `resume` is called at most once (`[EFF-14]`). What happens after it can therefore always wait until the end.

## What we did not choose
- **Generators for all code that uses effects:** This could also continue code later, for example after a network request. But every function between the `handle` and the operation would be a generator, which is slower and harder to read.
- **Passing the rest of the code along as a function:** It changes all code in the same way, and long loops would need a lot of stack.

## Costs
- Each clause that waits needs memory until the code is done. A loop with 10,000 operations keeps 10,000 of them, if the clause does something after `resume`.
- `resume` does not work yet inside of a `try` or another `handle` in a clause. The compiler reports it as not supported.
- An operation has to be answered before JavaScript does anything else, so this method is not enough for `Async`.

## Reconsider if
- `Async` is added. The functions that can wait then need another method, as `[EFF-26]` says.
- Programs need `resume` inside of a `try` or another `handle`.
