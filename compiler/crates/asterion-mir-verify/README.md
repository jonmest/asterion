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
- `src/rules/structure.rs`: the checks that need no ways through the code: every name refers to
  something that exists, a local gets its value from `Let`, `Declare`, or the two outputs of
  `TrySet` or `TryPush` at most once, and labels are unique and around the `Break` and `Continue`
  that name them. Once the counts are added to a
  program that calls `catch_panic`, every value that gives a stop signal is checked by a
  `Stopped`. A calculation that says nothing if its result does not fit always is.
- `src/walk.rs`, `src/changes.rs`, and `src/owners.rs`: the checks along the ways through a
  function. The walk keeps what each local holds on all ways that reach a statement, meets the ways
  at `if`, `switch`, labeled blocks, and the start of each round of a loop, and walks a loop again
  until what holds at its start settles. `owners.rs` is what each local holds: how many references
  it owns, and what taking, handing over, and letting go of one does to it. `changes.rs` invalidates
  borrowed values when a base is handed over, an array function or a `TrySet` or `TryPush` changes
  it, or a call can change a cell. `TrySet` and `TryPush` take the array over and give a changed flag
  and the resulting array; the emptied-place rule knows `TrySet` as the replacement of an element on
  the way.
- `src/cells.rs`: finds the class of the value in each cell, an object whose one field may change at
  any time (`Holds::Cell`).
- `src/rules/marks.rs`: checks that a cell goes only to locals that are marked as cells, because only the
  mark says that other code can change what is read there.
- `src/rules/kept.rs`: checks of each local without counts that is marked as kept by the caller that its value stays
  until the function ends, and that nobody takes it over.
- `src/rules/handlers.rs`: checks that a handler is always that of the effect that the code around it means
  (`Holds::Handler`): in both sides of a call, a lookup, what a clause captures, and an operation, which takes one of
  its clauses. It also checks that a handler, which has no count as an argument, goes nowhere where it could live on.
  It cannot see whether a type parameter in the text of an effect stands for the same as in another one.
- `src/rules/passed.rs` and `src/rules/numbers.rs`: check that no number comes to code that reads an object: as an argument, in
  what a closure captured, as a result, or where a field is read. A local without counts can hold an object that somebody else keeps,
  so its class does not tell. The check follows the numbers that code makes through all functions that pass them on. It
  says nothing of a variable that changes, of a field of an ordinary object, and of a type that the code does not know.
  A call and a closure also have as many values as their function takes. Only a debug build of the compiler checks this,
  which is what all tests use, until it was quiet for long enough (decision 0120).
- `src/rules/words.rs`: checks the further words of functions: each `Return` gives as many as the function says, each call
  takes every one once and right away, both sides agree on which are objects, and nobody calls such a function without its
  name.
- `src/made.rs`: which fields of the objects that a function makes hold objects. A local without
  counts that is read from one needs that object too.
- `src/rules/emptied.rs`: checks that a place from which `ast_empty_place` took an array has one again before other
  code runs or somebody reads it. It does not prove that a position that is checked again in between fits.
- `src/rules/stops.rs`: checks that the value of a stop, which is in a local without counts, is passed on exactly
  once on each way. Where only some of the ways that meet have one, and where
  another stop goes on meanwhile, it says nothing.
  Both rules run only in debug builds of the compiler: they know the shapes that the compiler makes today, and
  nobody proved that there are no others. The tests and the random programs use such a build.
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
  after the base is handed over, an array function changes it, or a call can change its cell. A value
  that is borrowed from a cell is not lent to code that runs, which can change the cell meanwhile. A
  loop whose ways do not settle is a mistake, and so is a `SetField` of an object that is not a
  cell. A cell field gets a value of the same class. A call gives away exactly the arguments that the
  function takes over (`Function::taken`).

## What callers rely on

- A mistake after `add_counts` is a compiler bug, not a user error.
- The messages refer to the numbers of the statements in the printed form (`ASTERION_DEBUG_MIR=1`).

- Which function of the runtime library borrows, takes over, or lets code of the program run is said in
  `asterion-abi` (`RuntimeFunction::first` and `runs`), and believed here. A test of the runtime library calls
  the functions and compares the counts, and what others see of the arguments (`runtime/src/contracts/`).

## Tests

The tests of the check are in `asterion-mir-counts` (`tests/it/verify.rs`, `cells.rs`, and `rules/`), because most of them
test the counts and use the check to judge them. That crate uses this one for tests only
(`test-only` in `compiler/layers.toml`). From `compiler/`:

```text
cargo nextest run -p asterion-mir-counts --locked
```
