# `asterion-mir-counts`

`asterion-mir-counts` adds the reference counts to MIR (ARC-14) and the ways out of a panic inside
`catch_panic`, moves the lets-go of values to their last use, and makes deliberate mistakes in the
counts for tests. It takes a lowered MIR `Program` from `asterion-mir` and gives one back.

## How it works

1. **`add_counts`** (`src/counts.rs`) first runs the panics pass (`src/panics.rs`), then puts `Dup`
   where a value gets another owner and `Drop` where an owner lets go of it. The module comment of
   `counts.rs` states the whole rule: a reference has one owner at a time, parameters are borrowed,
   and a value that is handed over is `Dup`ed first. The question which values hand over, borrow,
   or give a stop signal is answered by `asterion_mir::ownership`, which the check of MIR follows
   too, so that the two cannot drift apart.
2. **The panics pass** (`src/panics.rs`). Inside `catch_panic` a panic does not end the program:
   the function of the runtime library gives back the message, and each function on the way leaves
   with the stop signal `PANICKED`, letting go of what it owns and running no deferred code. The
   pass adds a `Stopped` check after every value that gives a signal and has none. A program that
   never calls `catch_panic` gets nothing from it (`asterion_mir::ends::catches`).
3. **`release_early`** (`src/release.rs`) moves the `Drop` of a local from the end of its block to
   right after its last use, so that the lists at the ways out of a function hold only what is
   alive there. The check of MIR proves the result as it proves the counts. A variable that a
   debugger shows keeps its value until its block ends.
4. **`remove_copies`** (`src/copies.rs`) removes the copy of a mutable variable when the copy is
   only read before the variable changes, and **`remove_borrowed_counts`** (`src/borrows.rs`)
   removes the `Dup` and `Drop` of a borrowed field read that is only read before its
   object changes. `src/flow.rs` follows the blocks and labels to know whether a change can reach a
   read; a change includes a `Drop`, `Set`, or `SetField` of the object, an in-place array function
   of the runtime library on the array, and a local that a closure captures or a cell holds. A
   `Stopped` block that falls through is part of its way. A field read from a closure, a cell, or a
   local read from one keeps its count. An argument of a call or a closure call keeps its count,
   and `Set`, copies made both ways, and parameters that can hold the same object keep a count
   from being removed. A borrowed read with a `Dup` only later on one way stays borrowed. The
   check of MIR proves each result.
5. **`reuse_in_place`** (`src/reuse.rs`) lets a new object take the memory of an old one when the
   old one is replaced with a value of the same tag and shape and its count is one. `src/place.rs`
   and `src/reads.rs` find the locals that own a reference at each `new` and the borrowed reads
   that are still used after it, across branches and loops. The pass changes an object only when it
   owns a reference on every way and no borrowed read from it is used later. It adds a run-time
   check. The new object must be one that holds objects. The check of MIR and the object check of
   the runtime library prove the result.
6. **`make_slip`** (`src/slip.rs`) deliberately breaks the counts of a program. It exists only so
   that tests can show that the check and the object checks of the runtime library find the
   mistake.

## What callers rely on

- `add_counts` gives MIR that passes `verify(..., Stage::Counted)`. A failure of that check is a
  compiler bug, not a user error.
- `release_early`, `remove_copies`, `remove_borrowed_counts`, and `reuse_in_place` run after
  `add_counts` and keep what the check proves.
- What a pass does to a function depends on no change that it makes to another one, so each pass
  goes through the functions on several processors (`Cores::each`). What it needs to know of the
  whole program, such as which functions never return, it finds out before that.
- Nothing here reads files, prints, or decides memory layout.

## Tests

The tests of the counts and of the check live here, because most of them test the counts and use
the check to judge them:

- `tests/it/counts.rs`: expected `Dup` and `Drop` on hand-written functions.
- `tests/it/stops.rs`: counts and checks around calls that can be stopped, cells, and parameters.
- `tests/it/panics.rs`: the ways out of a panic.
- `tests/it/release.rs`: the release of values after their last use.
- `tests/it/reuse.rs`: reuse of an old object in place.
- `tests/it/simplify.rs`: removing copies and borrowed counts.
- `tests/it/verify.rs`: broken MIR, showing that each mistake is found at the right statement.
- `tests/it/mir.rs`: small helpers for writing MIR by hand.

From `compiler/`:

```text
cargo nextest run -p asterion-mir-counts --locked
```
