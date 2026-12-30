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
