# `asterion-mir-counts`

`asterion-mir-counts` adds the reference counts to MIR (ARC-14) and the ways out of a panic inside
`catch_panic`, and makes deliberate mistakes in the counts for tests. It takes a lowered MIR
`Program` from `asterion-mir` and gives one back.

## How it works

**`add_counts`** (`src/counts.rs`) is one pass over the whole program. Before it looks at the functions
one by one, it finds four things out about all of them:

1. **The ways out of a panic** (`src/panics.rs`). Inside `catch_panic` a panic does not end the program:
   the function of the runtime library gives back the message, and each function on the way leaves
   with the stop signal `PANICKED`, letting go of what it owns and running no deferred code. A
   program that answers requests (PRG-100) has the same checks, and its deferred code runs on the
   way out. This adds a `Stopped` check after every value that gives a signal and has none. A
   program that neither calls `catch_panic` nor answers requests gets nothing from it
   (`asterion_mir::ends::panics`).
2. **What a debugger shows** (`src/kept.rs`): such a variable is read at the end of its block, so it
   keeps its value until then.
3. **The classes of arguments** (`src/classes.rs`) of functions that stand for others as values, whose locals
   hold any word.
4. **Which parameters a function takes over** (`src/lent/takes.rs`). It takes one over if it hands it on or changes it.
   Then its caller gives its own reference away if it does not need the value any more. A function whose address is a
   value borrows all of its parameters, because whoever calls it does not know which one it is.

A variable that only walks through a parameter that the caller keeps, as a loop along a list does, becomes a local
without counts (`src/lent/walks.rs`), unless a debugger may show it. So do the handlers that a function got from its caller, where they
only go into the object of handlers for another function (`src/lent/rows.rs`).

Then each function is walked once from its end to its start (`Counter`). At every statement it is known which locals
are still needed (`src/live.rs`): what reads a value last also lets go of it, or gives its reference to the new
owner. A local that is read from another one borrows, as long as that one keeps the value (`src/about.rs`). So does a
handler that is looked up: the object of handlers keeps it, as an object keeps its fields. The module
comment of `counts.rs` states the whole rule. A local that borrowed something that goes or changes too early gets a
reference of its own (`src/conflicts.rs`), and the function is walked again.

The question which values take over, borrow, or give a stop signal is answered by
`asterion_mir::ownership`, which the check of MIR follows too, so that the two cannot drift apart.

**`make_slip`** (`src/slip.rs`) deliberately breaks the counts of a program. It exists only so that
tests can show that the check and the object checks of the runtime library find the mistake.
**`add_counts_but`** leaves out one reference that a borrowed value needs, for the same purpose.

## What callers rely on

- `add_counts` gives MIR that passes `verify(..., Stage::Counted)`. A failure of that check is a
  compiler bug, not a user error.
- A value that nobody else has is changed in place, also through several functions, because nobody keeps a
  reference longer than it is needed.
- Several processors share the functions, for the ways out of a panic and for the counts themselves. What a
  function takes over (`src/lent/takes.rs`) is found for all of them together, on one processor, between these.
- Nothing here reads files, prints, or decides memory layout.

## Tests

The tests of the counts and of the check live here, because most of them test the counts and use
the check to judge them:

- `tests/it/counts.rs`: expected `Dup` and `Drop` on hand-written functions.
- `tests/it/borrowed/takes.rs`: which parameters a function takes over.
- `tests/it/borrowed/loops.rs`: when a value that a loop reads and may keep gets its count.
- `tests/it/borrowed/maps.rs`: when a value of a map needs a count.
- `tests/it/borrowed/rows.rs`: which handlers go into an object of handlers without a count.
- `tests/it/borrowed/walks.rs`: which variables walk through a parameter without counts, and which cannot.
- `tests/it/cells.rs`: variables that other code can change while a function reads their value.
- `tests/it/stops.rs`: counts and checks around calls that can be stopped, cells, and parameters.
- `tests/it/panics.rs`: the ways out of a panic.
- `tests/it/release.rs`: the release of values after their last use.
- `tests/it/simplify.rs`: what borrows, and what needs a reference of its own.
- `tests/it/verify.rs`: broken MIR, showing that each mistake is found at the right statement.
- `tests/it/mir.rs`: small helpers for writing MIR by hand.

What whole programs make is counted in `asterion-cli/tests/it/counts/waste.rs`.

From `compiler/`:

```text
cargo nextest run -p asterion-mir-counts --locked
```
