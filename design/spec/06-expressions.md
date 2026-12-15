# 06 — Expressions, Pattern Matching & Control Flow

## 1. Expression-Oriented Semantics & Blocks
- **[EXP-01]** Asterion is expression-oriented: blocks, `if`/`else`, `match`, and `handle` evaluate to a value.
- **[EXP-02]** A block `{ stmt1; stmt2; expr }` evaluates each statement in order and yields the value of its final expression; if the block ends with a statement or is empty (`{}`), it yields `()` (`Unit`).
- **[EXP-03]** Evaluation order is strictly left-to-right for function arguments, tuple elements, record fields, binary operands, and pipeline stages.

## 2. Bindings & Local Mutability
- **[EXP-04]** `let pattern = expr` introduces immutable bindings scoped to the enclosing block; irrefutable patterns (identifiers, tuples, records, single-variant ADTs) are permitted directly.
- **[EXP-05]** `let mut ident = expr` introduces a locally mutable binding; `mut` is restricted to local bindings and `unique` parameters per `[MODE-10]` and SHALL NOT appear on module-level bindings.
- **[EXP-06]** Shadowing an existing local binding in the same or inner scope with a new `let` is permitted.
- **[EXP-07]** Assignment (`ident = expr`) is an expression of type `Unit` and requires `ident` to be declared `mut`.

## 3. Function Calls, Labeled Arguments & Pipelines
- **[EXP-08]** Function parameters MAY be called positionally or by label (`transfer(from: a, to: b, amount: 100)`); once a labeled argument is used in a call, all subsequent arguments in that call SHALL be labeled.
- **[EXP-09]** Shorthand punning is permitted when the variable name matches the parameter label (`transfer(from:, to:, amount:)`).
- **[EXP-10]** The pipeline operator `lhs |> f(args...)` desugars to passing `lhs` as the first unlabeled argument of `f` (`f(lhs, args...)`).
- **[EXP-11]** A placeholder `_` MAY be used in a pipeline stage to position `lhs` in a non-first or labeled argument slot (`x |> clamp(_, min: 0, max: 10)`).

## 4. Pattern Matching & Exhaustiveness
- **[EXP-12]** `match scrutinee { pat1 => expr1, pat2 => expr2 }` evaluates arms top-to-bottom and executes the first matching arm.
- **[EXP-13]** Supported patterns:
  - Literals (`0`, `"ok"`, `true`, `'a'`), wildcards (`_`), and variable bindings (`x`).
  - Tuples `(p1, p2)` and records `{ field1: p1, field2, .. }` (`..` ignores remaining fields).
  - ADT variants (`Some(x)`, `Err(NotFound)`).
  - Or-patterns (`Pending | Retrying => ...`); every alternative in an or-pattern SHALL bind the exact same set of variable names with identical types and modes.
  - As-patterns (`x @ Some(_)`), binding the whole matched value alongside inner destructuring.
- **[EXP-14]** Arms MAY carry boolean guards (`pat if cond => expr`); guards SHALL be pure or restricted to the enclosing effect row.
- **[EXP-15]** Every `match` expression SHALL be statically checked for **exhaustiveness** (all reachable values covered) and **redundancy** (unreachable arms emit a warning or error).
- **[EXP-16]** Guarded arms (`if cond`) are NOT assumed exhaustive by the compiler unless an unguarded fallback covers the remaining cases.

## 5. Control Flow
- **[EXP-17]** `if cond { a } else { b }` requires `cond: Bool` and unifies the types of both branches; it desugars to `match cond { true => a, false => b }`.
- **[EXP-18]** `if cond { a }` without an `else` branch requires `a: Unit` and evaluates to `()`.
- **[EXP-19]** `for pat in iter { body }` iterates over any type implementing the `Iter` trait (including ranges `0..n` and `0..=n`); `body` has type `Unit`.
- **[EXP-20]** `while cond { body }` and `while let pat = expr { body }` repeat while the condition or pattern holds; `body` has type `Unit`.
- **[EXP-21]** `break` exits the innermost enclosing loop; `continue` advances to the next iteration; both have type `Never` and run pending `defer` expressions per `[EXP-33]`.
- **[EXP-22]** `return expr` exits the enclosing function immediately (type `Never`) and runs pending `defer` expressions per `[EXP-33]`.

## 6. Record Updates & Field Access
- **[EXP-23]** `{ base with f1: v1, f2: v2 }` constructs a new record of the same type as `base`, overriding only the specified fields; all specified fields SHALL exist on the record type and match their declared types.
- **[EXP-24]** If `base` is `unique` and consumed by the update, the native backend SHALL reuse `base`'s allocation in place per `[MODE-10]`.
- **[EXP-25]** Tuple elements are accessed by zero-based index (`pair.0`, `pair.1`).

## 7. Closures
- **[EXP-26]** Closures use pipe syntax: `|x, y| x + y` or `|x: i32| -> i32 { ... }`.
- **[EXP-27]** Closure parameter types, return types, effect rows, and modes (`local`, `unique`, `once`) are inferred from context and captured bindings per `[MODE-20]`–`[MODE-21]`.

## 8. String Interpolation & Tagged Templates
- **[EXP-28]** Plain interpolated strings (`"Hello, {name}!"`) require each interpolated expression to implement `Display` (or `ToString`) and evaluate to `String`.
- **[EXP-29]** A tagged template `tag"

## 9. Tail-Call Optimization
- **[EXP-30]** **Self-Tail-Calls:** Direct self-recursive calls in tail position SHALL execute in constant stack space on both Native and JS targets (on JS, self-tail-calls lower directly to `while (true)` loops without trampolines).
- **[EXP-31]** **General & Mutual Tail Calls:** General and mutually recursive tail calls SHALL execute in constant stack space on Native targets (via Cranelift/LLVM tail-call conventions); general/mutual tail-call optimization is NOT guaranteed on the JS target in v1.

## 10. Cleanup with `defer`
- **[EXP-32]** `defer expr` is a statement that schedules `expr`, of type `Unit`, to run when the enclosing block ends. It takes effect only once execution reaches it.
  ```ml
  let tx = Db.begin()
  defer tx.rollback_if_open()
  let user = find_user(id)   // if this fails, the rollback still runs
  tx.commit()
  ```
- **[EXP-33]** Deferred expressions SHALL run however the block ends: normally, through `return`, `break`, `continue`, or `?`, because a handler stopped it per `[EFF-13]`, or because its fiber was cancelled. `panic` is the only exception, per `[MODE-26]`.
- **[EXP-34]** Deferred expressions in a block run in reverse order, last declared first, after the block's result has been computed. In a loop body they run at the end of each iteration.
- **[EXP-35]** A deferred expression runs with the same effect handlers in scope as its block, and its effects count toward the enclosing function's effect row.
- **[EXP-36]** A deferred expression SHALL NOT fail outward:
  - An operation returning `Never` (e.g., `Fail.raise`) SHALL be handled inside the deferred expression; otherwise it is a compile-time error.
  - `return`, `break`, `continue`, and `?` SHALL NOT exit the deferred expression.
  - If a handler outside the deferred expression stops any other operation it performs, the program panics.
  - Cancellation is held back until the deferred expression finishes.
- **[EXP-37]** A deferred expression counts as a use at the end of its block: a `unique` or `once` binding it mentions SHALL NOT be consumed earlier in the block.
- **[EXP-38]** A call made while its function has pending deferred expressions is not a tail call, so `[EXP-30]` and `[EXP-31]` do not apply to it.
