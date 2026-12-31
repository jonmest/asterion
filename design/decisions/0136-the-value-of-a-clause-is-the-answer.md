# 0136 — The Value of a Clause Is the Answer

**Date:** 2026-12-31

**Status:** Decided. Rules: `[EFF-12]`, `[EFF-13]`, `[EFF-14]`, `[EFF-61]`. It changes what [0116](0116-code-that-looks-the-same-means-the-same.md) and the examples of older records say about `resume`.

## Context
A clause of a handler was ended by its value, and `resume(value)` answered. We counted what clauses do:

| Clauses | Library (602) | Examples (192) |
|---|---|---|
| Answer with `resume(..)` and do nothing else | 368 | 114 |
| Do something first, and then answer | 178 | 74 |
| Do something after the answer | 0 | 0 |
| Never answer, as those of `Fail.raise` | 46 | 3 |
| Answer only on some paths | 10 | 1 |

So the usual case had a word, and the rare one had none. That had a price in three places:

- **An operation that can fail is answered with a `Result`,** so a clause said `resume(Ok(value))`, and `resume(Ok(Ok(value)))` where the value is a `Result` itself.
- **A `?` in a clause ended the code around the handler,** and not the one operation. In a service, that is the server.
- **A forgotten `resume` ended the program without a word** where the types agreed. A warning said so for `Unit`.

## Choice
| To | Write |
|---|---|
| answer | the value |
| end the `handle` | `stop value` |
| do something after the answer | `resume(value)`, and then that |

A clause is like the function that the operation stands for: the same result, the same failure, `return` and `?` as everywhere. `stop` and `resume` are what only handlers can do, and each is a word that a reader can look up.

- **`resume` as the last thing is an error,** and not another way to answer. Two ways would both live on, and a `resume` would no longer say that something follows.
- **A clause with `resume` has it on every path.** Nobody has to know what the value of the other half means.
- **`?` has one meaning in all clauses.** In one with `resume` it is an error.
- **The value of a `stop` is the value of the `handle`, so what fails in it fails there.** A clause has two ways to fail, and each is written where it is meant: `load(id)?` answers with the failure, and `stop Fail.raise(refusal)` ends the `handle` with it. In 13 clauses of our examples, the second was meant, as for a request without a session.
- **A clause of an operation that never returns answers nobody,** so its failures go to the code around the `handle` as well.
- **Only the front of the compiler knows of this.** Core has the clauses that it had. A clause that ends with its answer becomes the same code as before. One with a `stop` or `return` before its end becomes a closure that is called at once.

Koka, OCaml, and Effekt let a clause say each time how the code goes on, with `resume` or `continue`, and Koka has a word of its own, `fun`, for clauses that only answer. We have the usual case without a word.

## What a reader could miss
- **`Http.ask(call) => Http.ask(call)?` does not call itself.** The guide says so at the first example, and the editor over such an operation.
- **An older program can still compile where a clause without `resume` has the type of its operation:** its value answers now. `cargo xtask clauses` writes older programs anew, and the error about a `resume` at the end says it as well.

## What we did not choose
- **`fn Stock.take(item, count) { .. }`** beside `=>`: two ways to write a clause, and a `?` that means something else in each.
- **`Stock.take(item, count) = ..`** differs from `=>` in one sign, with a large effect.
- **`resume` with the plain value, and `resume.fail(problem)`.** 136 clauses of the library pass on what another operation gave, and need the `Result` as it is.
