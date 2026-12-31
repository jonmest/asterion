# 0118 — A Closure That Changes a Variable Has an Effect

**Date:** 2026-12-30

**Status:** Decided. The owner decided that a function without `does` gives the same for the same values, and chose the name `Mutate`. How the compiler finds the effect is decided here. Rules: `[EFF-59]`, `[EFF-06]`, `[MODE-20]`.

**Changed by [0119](0119-a-stream-is-a-value.md):** streams have no cells any more, so six of the files below have none, and `unfold_from` is gone.

## Context
`[EFF-06]` promises that a function without effects always gives the same result for the same arguments. That was not true:

```ml
fn twice(count: fn(i32) -> i32) -> (i32, i32) { (count(1), count(1)) }

fn main() {
  let mut sum = 0
  print_line(twice(fn(n) { sum += n; sum }).debug())   // (1, 2)
}
```

The closure changes a variable, and its type said nothing about it. The same call gave two results in a function that looks as if it only calculates. Whoever reads the type is misled, and the compiler can never join two equal calls.

## Choice
**One effect without operations, `Mutate`, for each variable.** A closure has it if it changes a `mut` variable from outside, or reads one that can change while the closure can still be called. It goes from the closure to what calls it, as every effect does, and ends with the block of the variable. The closure cannot leave that block anyway, so nobody outside could see the change. A function that adds up in a variable of its own has no effect, and no signature of the library or of a program had to say anything new for its callers.

**For each variable, and not once for all.** An inner block takes away the effects of its own variables only. With one mark for all of them, the end of the inner block would hide that an outer variable changes.

**While the closure can still be called.** The first form of the rule was "changed after the closure was made". It stopped right code, such as a closure in a loop that reads the counter: the call is over before the counter changes. A closure that is an argument ends with its call. So a closure without the effect behaves as if it had copied its values, and that is what the compiler may rely on: two of them are equal only if the copied values are.

**A program cannot write `Mutate`.** Nothing declares it. A function that takes such a closure says `does E`, and with it the effect ends where it should. We tried `does Mutate` in a signature: the compiler then no longer knows which variable is meant, so the effect stays in every caller, also where nobody can see the variable. When something of the library has the effect for its callers, it needs a declaration and a place.

**What is not said by the order of the code counts as a change.** Code in another closure, in a clause of a `handle`, or in a loop around both can run while the closure can be called. The compiler does not follow what is called when.

## What we did not choose
- **To allow such closures where a function has any other effect.** `fn run(step: fn() -> i32 does Fail[String]) -> i32` handles the failure and has no effect itself, so the same call could still give two results.
- **A switch for the library.** What it needed was written in a form that any package could use, except for the cells below.
- **A second effect for variables, beside one for cells.** One idea is enough.

## What it found
With the first form, 61 places in the library, the examples, and the tests did not fit, and none of them gave a wrong result. With this one, 44 were left. In 39, a function that passes a closure on did not say `does E`, mostly helpers of tests. Two tests did on purpose what is an error now, and one closure with a name became an argument.

An operation of an effect that takes a function, and a trait that is implemented for `fn(i32) -> Unit`, cannot get such a closure at all: neither has room for a row variable. No program did that, only tests of how tasks share a handler.

Two places had to be written in another way, because a function that is kept takes a function, and its type is fixed before the variable exists:
- `exchange` of `std/net/remote/page` counts the calls of a body. It has the effect `CallNumber` for that now, and a handler that counts.
- `Stream.unfold_from` counts what a step has read. It keeps that in the cell that it had already, for a step that is stopped. **Its `ask` gives another value each time, and its type does not say so.** This goes when streams are written without cells.

## Where the promise does not hold yet
**`std/core/cell` changes a value and says `does ()`.** Only the library can use it. A function of the library that uses it can give another result for the same values, and its type does not say so. The same holds for an open stream (`[EFF-06]`).

We tried what happens if cells have the effect: 68 public functions would say it, and 53 of them have other effects already. That tells a reader too little. So the cells go first from where they need not be: from streams, from readers, and from handlers for tests. What is left at the end gets the effect. These 42 files use a cell today:

| Folder | Files |
|---|---|
| `async/cache` | the module itself |
| `async/rate` | the module itself |
| `async/together` | the module itself |
| `cloud/aws` | `connect`, `keys`, `streams` |
| `cloud/storage` | `folder/connect`, `folder/reading`, `folder/writing`, `memory`, `s3/bucket`, `s3/connect`, `s3/reading`, `sending`, `source`, `sums`, `watching` |
| `core/stream` | `state`, `stream`, `writer` |
| `database/redis` | `client/listening`, `client/pool`, `driver`, `memory/waiting`, `streams/consuming`, `streams/entry`, `topics` |
| `encoding/inner` | `parts` |
| `net/http` | `arrival`, `inner/event_reading`, `inner/multipart`, `serving`, `socket`, `streaming` |
| `net/kafka` | `handling`, `memory`, `observed` |
| `net/tcp` | the module itself |
| `system/zip` | `inner/state` |
| `web/page` | `inner/session`, `inner/shared`, `state` |

**Core does not know the effect.** The checker leaves it out of the types that it hands on. Until that changes, no step after it may join, move, or leave out the call of a function value because its effects are empty. The tests in `EFF_59_calls_that_look_equal.ast` fail if one does.

## Costs
About 700 lines in the checker. Checking the library takes as long as before.
