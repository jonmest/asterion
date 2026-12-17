# 0015 — Traits in JavaScript

**Date:** 2026-12-17

## Context
In `fn print[T: Show](x: T)`, the code calls `x.show()` without knowing the type of `x`. JavaScript has to find the right function. The value often does not help: an `i32` and a `u8` are both ordinary numbers in JavaScript, and `T.parse(text)` has no value at all.

## Choice
- An implementation becomes an object with its functions. A function gets one such object for each bound of its type parameters, as a hidden parameter: `print(5)` becomes `$print($impl_Show_for_i32, 5)`. In Core, this is called evidence.
- `impl[T: Show] Show for List[T]` becomes a function. It gets the object for `T` and returns the one for `List[T]`. The same happens to `impl[T] Check for List[T]` if one of its functions needs to know what `T` is, because it can fail with `Fail[T]`.
- The object of an implementation also leads to those of the traits that its trait requires. With `trait Ord: Eq`, the object for `Ord` is enough to call functions of `Eq`.
- If the type is known, the call goes directly to the function of the implementation, without the object.
- A function with a body in a trait exists once. One of its hidden parameters is the object of the implementation that uses it.
- Some functions need more hidden parameters because of their effects (`0013-failures-in-javascript.md`). All implementations of a function have the same ones, because a caller does not know which implementation it calls. What the trait says about effects counts as well, even if every implementation has fewer.

The checker finds the evidence. The steps after it never search for an implementation.

## What we did not choose
- **Functions on the values themselves**, as in JavaScript classes: Numbers of different types look the same, functions without `self` have no value, and an implementation for a type of another module would have to change that type.
- **A copy of each function for each type:** This is faster, and probably right for machine code. In JavaScript, programs become larger, and the code is harder to recognize. Core keeps the types of every call, so another target can still make copies.

## Costs
- A call through a bound takes a little longer than a direct one.
- `List[List[T]]` creates an object for each level, again for each call that needs it.

## Reconsider if
- Creating these objects takes a noticeable part of the time of a real program. They could then be kept.
