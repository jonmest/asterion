# `asterion-mir-simplify`

`asterion-mir-simplify` takes out of MIR what a program does not need (ARC-11, decision 0109): objects that are made
and opened at once, lookups of handlers that are known, and calls of small functions. It takes a lowered MIR `Program`
from `asterion-mir-lower` and gives one back that does the same, before `asterion-mir-counts` adds the reference counts.

## How it works

First `turns.rs` takes the turns of handlers out of a program that has no tasks (decision 0125). Then `simplify` goes
through the functions, first those that others call (`src/order.rs`). Several processors share them:
a function begins when all that it calls is done, and functions that call each other in a circle are done one after
the other, in one group. For each function, two steps go round until nothing changes, or until a limit (`src/rounds.rs`):

1. **`inline.rs`** puts the code of small functions in the place of their calls. The place of the code goes along
   (`sites.rs`), so that a panic lists the same calls. A new place gets a number of its group at first, and its last
   one at the end, so that no number depends on which processor was faster.
2. The small passes in `src/passes/`, each of which gives the others something to do:

| File | What it does |
|---|---|
| `known.rs`, `simpler.rs` | Replaces what is known: a copy, a field or the variant of an object that the function made, a call of a closure that it made, a handler that it made, an `if` whose condition is known |
| `tidy.rs` | Takes labels and `Break`s away that are not needed, and moves code after a block into the only branch that goes on |
| `place.rs` | Lets a local begin where it gets its value |
| `thread.rs` | Moves a `match` into the branches that say which variant they give |
| `made/later.rs` | Makes an object in the one branch that uses it, if nothing on the way there can tell |
| `groups.rs`, `scalars.rs` | Takes objects apart that never leave the function: their fields become locals. A step that takes an array out of such an object takes it out of the local |
| `unused.rs` | Takes out values that nobody reads, if calculating them changes nothing |

Then two steps look at all functions at once (decision 0120):

- **`opened.rs`** gives a function the fields of an object in its place, if it only reads them and some caller makes the
  object right there.
- **`unread.rs`** finds which arguments and captured values nobody reads. A call passes zero for them.

The functions that changed go through the small passes once more, so that nobody makes what was passed.

At the end of both times, `taken.rs` lets a value leave its map before `update` changes it. `emptied.rs` reads what a
step still needs of a variable before the step takes an array out of it, `early.rs` reads the fields of an object before
something takes one of them over, and `made/once.rs` makes a closure or a handler before a loop if each round would make
the same one. `reached.rs` takes out the functions, static objects, and locals that nothing names any more. `uses.rs` and
`fresh.rs` are what the passes
share.

## What callers rely on

- The result passes `asterion_mir_verify::verify(..., Stage::Lowered)`, and the program does the same in the same order.
- **A call is never joined with another one, moved, or left out**, also if its type has no effects: a function value can
  change a variable outside of it, and a stream, a cache, or a cell gives something else each time.
- No pass knows a function of the standard library or of the runtime library by its name, but for the lookups of
  handlers, for the one that takes an array out of its place before a change, and for those that find, read, and change
  the value of a key, which are parts of the language.
- The result is the same with one processor and with many, also in the numbers of the places.
- A program for a debugger does not come here, because it shows each variable.

## Heads-up when changing it

- **What reads without looking like it** is listed in `unread.rs`: a value that is taken for one that nobody reads crashes
  the program. A test forgets each value on purpose (`simplify_but`, `ASTERION_COUNT_SLIP=unread-<number>`), and the
  check of MIR has to find it. Somebody who changes the analysis or the check runs that first.
- **What a function needs of others has to be in `order.rs`.** The code of a function that its text, or a static object
  in it, does not lead to may be ready or not. A pass that looked at it would make the program depend on the
  processors.
- A local without counts (`Class::Number`) can hold an object: the handlers of a function, and the value of a stop,
  which passes its one reference on. `known.rs` says when an object can stand for one.
- The limits (`SMALL` and `LARGE` in `inline.rs`, `ROUNDS` in `rounds.rs`, `PASSES` in `passes/run.rs`) keep the programs small and the
  compiler fast. They are not chosen for one program: decision 0109 has the numbers.

## Tests

`tests/it/` has small functions written by hand, with what is left of them, and the check of MIR after each.
`cores.rs` there compares one processor with many. What whole
programs make is counted in `asterion-cli/tests/it/counts/waste.rs`, together with programs where these steps must not happen.

```text
cargo nextest run -p asterion-mir-simplify --locked
```
