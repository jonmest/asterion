# `asterion-mir-verify`

`asterion-mir-verify` is the check of MIR (ARC-19). It runs after lowering and after the counts are
added, and finds the mistakes of the compiler that would make a native program crash or leave
objects alive. It uses only `asterion-mir`, never the crate that adds the counts, so that it does
not share code with what it checks beyond the types and the facts that `asterion-mir` keeps for
both (`ownership`, `blocks`, `ends`).

## How it works

`verify(&Program, Stage, Cores)` returns a list of `Mistake` values, each with the function, the local,
and the numbered statement that it is about; it prints nothing. Several processors share the
functions, and the mistakes have the order of the program. The parts:

- `src/check.rs`: `Stage`, `verify`, and the `Reporter` that collects mistakes.
- `src/structure.rs`: the checks that need no ways through the code: every name refers to
  something that exists, a local gets its value from `Let` or `Declare` at most once, and labels
  are unique and around the `Break` and `Continue` that name them. Once the counts are added to a
  program that calls `catch_panic`, every value that gives a stop signal is checked by a
  `Stopped`.
- `src/walk.rs`, `src/changes.rs`, and `src/owners.rs`: the checks along the ways through a
  function. The walk keeps what each local holds on all ways that reach a statement, meets the ways
  at `if`, `switch`, labeled blocks, and the start of each round of a loop, and walks a loop again
  until what holds at its start settles. `owners.rs` is what each local holds: how many references
  it owns, and what taking, handing over, and letting go of one does to it. `changes.rs` invalidates
  borrowed values when a base is handed over, an array function changes it, or a call can change a
  cell, and records when an object was changed in place.
- `src/guards.rs`: finds the `Reusable` checks that guard a branch, and the cells whose one
  field may change at any time.
- `src/state.rs`: what a local can hold, and how two ways that meet are compared.
- `src/mistake.rs`: `Mistake` and what it is about. A mistake is data, not text: `Display` writes
  the message, and the names are those of the printed form of MIR.

## What each stage proves

- `Stage::Lowered`: lowered from Core, without counts. Every local has a value where it is used,
  and the names, labels, and local definitions are well formed.
- `Stage::Counted`: the counts were added. Also, every reference is owned, handed over, or let go
  of exactly once on every way through a function, including around branches, loops, returns, and
  stopped calls. A local that holds a borrowed value depends on the local it was read from, and
  using it after a `Drop`, `Set`, or `SetField` of that base is a mistake, and so is using it
  after the base is handed over, an array function changes it, or a call can change its cell. A
  loop whose ways do not settle is a mistake. A `SetField` of an object that is not a cell sits
  under a `Reusable` check of the same object with the same fields, on a value that the function
  owns. A cell field gets a value of the same class, a reuse check does not survive an alias or a
  call of its object, and reading an object after a guarded field write is a mistake.

## What callers rely on

- A mistake after `add_counts` is a compiler bug, not a user error.
- The messages refer to the numbers of the statements in the printed form (`ASTERION_DEBUG_MIR=1`).

## Tests

The tests of the check are in `asterion-mir-counts` (`tests/it/verify.rs`), because most of them
test the counts and use the check to judge them. That crate uses this one for tests only
(`test-only` in `compiler/layers.toml`). From `compiler/`:

```text
cargo nextest run -p asterion-mir-counts --locked
```
