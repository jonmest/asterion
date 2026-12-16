# CoreAsterion

A Lean 4 model of part of Core Asterion. Build it with `lake build`. There are no `sorry`s, and the theorems depend only on Lean's standard axioms.

## What is proved
| Theorem | File | Meaning |
|---|---|---|
| `type_safety` | `Soundness.lean` | A well-typed program never gets stuck |
| `no_escape_anywhere` | `Soundness.lean` | A reference into a block's memory never leaves the block |
| `once_safety` | `Once.lean` | A value that can be used once is never duplicated |
| `cleanup_exactly_once` | `Cleanup.lean` | Every registered `defer` runs exactly once, including in paused code that is never continued |

`Cleanup.lean` is a separate, untyped model that only tracks ownership. It treats each cleanup as one step that performs no effects.

## What the model covers
Functions, `let`, sums and products, effects with one operation and no type parameters, handlers that keep handling after `resume`, the modes `local` and `once`, and the capture rules for closures and `resume` (`[MODE-20]`, `[MODE-21]`, `[EFF-27]`, `[EFF-29]`).

The model is older than `design/decisions/0007-simpler-local.md`. It still allows pairs that contain `local` values and functions that return them. It also has `once`, which the language now only has as an idea for later (`design/decisions/0008-no-once.md`). The language now allows less, so it does not need new proofs for this.

## What it does not cover yet
In order of importance, because these rules carry the most risk:
1. Row variables and effects with type arguments (`[EFF-30]`)
2. Tasks, shared handlers, and cancellation (`[EFF-31]`–`[EFF-36]`)
3. `mut` variables, and closures that share them (`[MODE-20]`, `[EFF-33]`)
4. That `unique` values are never shared, and borrowing (`[MODE-08]`, `[MODE-33]`–`[MODE-35]`)
5. Cleanup that performs effects, and `panic` (`[EFF-28]`, `[EXP-36]`)
6. Generics, traits, and recursion
7. An evaluator that can be run and compared with the compiler (`[ARC-18]`)
