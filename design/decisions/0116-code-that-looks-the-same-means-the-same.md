# 0116 — Code That Looks the Same Means the Same

**Date:** 2026-12-30

**Status:** Decided. It is in `[EFF-60]`.

## Context
Somebody who did not know the language read the documents and wrote programs with them. In a few places the compiler took a program that did something else than its author meant, and said nothing. All of them are changed before the first release, because each change makes programs that were right before mean something else, or an error.

## Choice
### A closure that is only a call needs its `?`
`orders.map(save)` stops at the first failure. `orders.map(fn(order) save(order))` went on, and gave an array with a `Result` for each order. In every other language with closures the two are the same, and nobody sees a failure in the second one.

Now the second one is an error that asks for one of two forms: `orders.map(save)?`, or `orders.map(fn(order) attempt { save(order)? })` for a `Result` of each.

**Only closures that get a value.** A closure without parameters mostly wants the `Result`: `async.timeout(limit, fn() ask(address))` answers whether something came in time, and what came is another question. The library, the packages, and the examples do this in 11 places, and all of them are right. In closures with a parameter they never do. Ten places in tests did, and one program of the benchmarks, all on purpose. The mistake comes from going through many values, and not from one piece of work.

**Only if the function puts the value into something else.** `transaction(fn(tx) save(tx))` gives back what the closure gives, so its `Result` is as visible as that of `save(tx)`.

**Also at the end of a block.** `fn(order) { log.info("saving"); save(order) }` loses a failure in the same way. This stops one more place, in a test.

### A type and a trait with the same function
A program has a trait `Priced` with a function `total`, and implements it for the `Order` of a package. `order.total()` calls it. Then a new version of the package gives `Order` a function `total` of its own. Before, the same line called that one from then on, and nothing said so if the types fit.

Now this is an error that shows both calls, as it is for two traits (`[EXP-39]`). There is none if the package of the type implements the trait itself, because then the same people wrote both. The library needs that: `items.max()` is the function of `Array`, and arrays are `Ord`, whose function `max` is about two values.

### A minus before a number with a dot
`-5.0.max(0.0)` was the negative of `5.0.max(0.0)`, so -5, and whoever writes it wants the larger one of -5 and 0. Rust has the same trap and warns about it for some functions.

Giving the `-` to the number would only move the trap: `-2.abs()` and `-x.abs()` would then mean different things. So the form is an error that shows both ways to write it, `(-5.0).max(0.0)` and `-(5.0.max(0.0))` (`[GRM-17]`). `-x.abs()` stays as it is, as in other languages and in mathematics.
