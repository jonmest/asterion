# 0013 — Failures in JavaScript

**Date:** 2026-12-16

## Context
When code fails with `Fail.raise`, all calls up to the matching `try` end. `[ARC-26]` planned the same method for every target: a function returns a stop signal, and its caller checks for it after each call. JavaScript has `throw`, which already does this.

`throw` alone is not enough. JavaScript's `catch` catches everything, but a `try` in Asterion catches only one kind of failure, and never one that a type parameter hides (`[EFF-30]`).

## Choice
- In JavaScript, `Fail.raise` uses `throw`. The native target keeps the stop signal.
- Each `try` creates a handler. What is thrown says which handler it is for, and every other `try` throws it again. A panic is for none of them.
- Functions that can fail get the handlers for their effects as an additional last parameter. Functions without effects stay as they are.
- A handler is found by the effect with its type arguments, such as `Fail[i32]`. Where a type parameter `E` stands for effects, their handlers are kept apart from the others, as `[ARC-12]` says.

## What we did not choose
- **The stop signal in JavaScript as well:** Every call that can fail would need a check after it. The generated code would be longer and harder to read.
- **Looking for the handler when the failure is caught:** The nearest `try` for the same type would catch it, also if it was hidden by `E`.

## Costs
- The two targets stop code in different ways. The same programs in `tests/conformance/` have to check both.
- A generic function sometimes needs additional parameters: the text of a type, or a mark that tells the handlers of `E` apart.
- `throw` is slow compared to returning a value. A failure is meant to be rare.

## Reconsider if
- Programs fail so often that `throw` takes a large part of their time.
- Handlers that use `resume` need a method that could replace this one. They do not: `0014-handlers-in-javascript.md` builds on it.
