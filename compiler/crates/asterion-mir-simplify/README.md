# `asterion-mir-simplify`

`asterion-mir-simplify` takes out of MIR what a program does not need (ARC-11, decision 0109): objects that are made
and opened at once, lookups of handlers that are known, and calls of small functions. It takes a lowered MIR `Program`
from `asterion-mir-lower` and gives one back that does the same, before `asterion-mir-counts` adds the reference counts.

## How it works

First `whole/turns.rs` takes the turns of handlers out of a program that has no tasks (decision 0125). Then `simplify` goes
through the functions, first those that others call (`src/order.rs`). Several processors share them:
a function begins when all that it calls is done, and functions that call each other in a circle are done one after
the other, in one group. For each function, two steps go round until nothing changes, or until a limit (`src/rounds.rs`):

1. **`src/inline/`** puts the code of small functions in the place of their calls. The place of the code goes along
   (`sites.rs`), so that a panic lists the same calls. A new place gets a number of its group at first, and its last
   one at the end, so that no number depends on which processor was faster. A check after a call that only passes
   a stop on gets no way to it: what stops in the code of the call leaves the function by itself (`checks.rs`). In
   a program that answers requests, a panic goes on to the check of the call, and a panic that only a `handle` could
   catch passes the check without a question (`ends.rs`).
2. The small passes in `src/passes/`, each of which gives the others something to do:

| File | What it does |
|---|---|
| `known.rs`, `simpler.rs` | Replaces what is known: a copy, a field or the variant of an object that the function made, a call of a closure that it made, a handler that it made, an `if` whose condition is known, and a comparison that a branch has already asked |
| `masks.rs` | Writes the remainder of a number without a sign by a power of two as its lowest bits, which cannot panic, and a signed remainder that only a comparison with zero asks as those bits too |
| `tidy.rs` | Takes labels and `Break`s away that are not needed, and moves code after a block into the only branch that goes on |
| `place.rs` | Lets a local begin where it gets its value |
| `thread.rs` | Moves a `match` into the branches that say which variant they give |
| `made/later.rs` | Makes an object in the one branch that uses it, if nothing on the way there can tell |
| `words.rs`, `known.rs` | Finds the class of a value whose class depends on a word of type bits, when every word that reaches it says the same kind at that bit |
| `groups/`, `scalars.rs` | Takes objects apart that never leave the function: their fields become locals. A closure whose objects all have the same function is made again where one leaves. A step that takes an array out of such an object takes it out of the local |
| `unused.rs` | Takes out values that nobody reads, if calculating them changes nothing |

After that come the loops that fill an array, in `src/loops/` (decision 0124). The callers of a function get its code
without this, because they may know more about its arrays.

| File | What it does |
|---|---|
| `held.rs`, `held/trial.rs`, `held/sources.rs`, `held/steady.rs` | Knows which function a variable of a loop holds, as a stream does, and takes apart what it calls. A function with a loop comes to its call if it gets a known function or object, and a closure whose step already holds one function comes to its call as well |
| `join/pass.rs`, `join/region.rs` | Joins loops of which one only adds to an array and the next one only reads it. The array goes away, or stays when code after the loop needs it, and the statements that read it move after the joined loop |
| `join/scan.rs` | Says what a loop does, and so whether another one may run between its rounds. Making an array from a part of another, as `chunks` and `windows` do, counts as calculation |
| `join/again.rs`, `join/quiet.rs`, `join/limits.rs` | Lets a joined loop that would panic jump out, so that the loops run again as they were and panic as before |
| `join/lengths.rs` | Makes a number that counts of an array of which only the length is read |
| `wanted.rs` | Brings a function with a loop to its call if an array goes away for it: `sum` goes through one, `zip` fills one |
| `room.rs` | Gives an array its room before the loop that fills it, if the loop adds one element in each round and says how often it runs |
| `counted.rs` | Knows the loops whose rounds are counted before they begin |

The native build calls `in_place` (`src/passes/raw.rs`) after `simplify`, before the reference counts are added. It
replaces a call of `ArrayWithOwned`, `ArrayWithOwnedWide`, `ArrayPushOwned`, or `ArrayPushOwnedWide` with a `TrySet` or
`TryPush` statement and a branch whose rare side keeps the call. The raw statement asks the same question as
`Own::at_once` of the runtime library (a count of one, no part, and no places taken), the kind, and the room or the
position. It takes the array over, so a borrowed array gets a reference of its own first and the call copies it. A
program for a debugger keeps the calls.

Then two steps look at all functions at once (decision 0120):

- **`whole/results/`** lets a function give back the variant and the fields of an object in its place, as further words, if it always
  makes the object itself. `find.rs` finds such functions, `layout.rs` is the list of words, `open.rs` finds the words
  where a function returns, and `made.rs` makes an object of them where a caller needs one. A caller that only opens the
  result gets the words themselves (`direct.rs`).
- **`whole/opened.rs`** gives a function the fields of an object in its place, if it only reads them and some caller makes the
  object right there.
- **`unread.rs`** finds which arguments and captured values nobody reads. A call passes zero for them.

The functions that changed go through the small passes once more, so that nobody makes what was passed.

At the end of both times, and after loops became one, `first/taken.rs` lets a value leave its map before `update` changes it.
`first/emptied.rs` reads what a step still needs of a variable before the step takes an array out of it, `first/early.rs` reads the
fields of an object before something takes one of them over, and `made/once.rs` makes a closure or a handler before a loop
if each round would make the same one. `reached.rs` takes out the functions, static objects, and locals that nothing names
any more. `uses.rs` and `fresh.rs` are what the passes
share.

## What callers rely on

- The result passes `asterion_mir_verify::verify(..., Stage::Lowered)`, and the program does the same in the same order.
- `in_place` gives the same program on every processor. It does not know the names of functions of the standard
  library, only those that change an array of the runtime library.
- **A call is never joined with another one, moved, or left out**, also if its type has no effects: a function value can
  change a variable outside of it, and a stream, a cache, or a cell gives something else each time.
- No pass knows a function of the standard library or of the runtime library by its name, but for the lookups of
  handlers and for those that take an array out of its place before a change, add an element to one, make an empty one
  with room, and find, read, and change the value of a key, which are parts of the language.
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
- **What a joined loop may do** is in `join/scan.rs`. It says no to everything that it does not know. A new value or
  statement of MIR belongs there only if nobody can see that it ran more often, earlier, or not at all.
- The limits (`SMALL`, `STEP`, and `LARGE` in `src/inline/`, `ROUNDS`, `ASSUMED`, and `LONGER` in `rounds.rs`, and `PASSES` in `passes/run.rs`)
  keep the programs small and the compiler fast. They are not chosen for one program: decision 0109 has the numbers.

## Tests

`tests/it/` has small functions written by hand, with what is left of them, and the check of MIR after each.
`requests.rs` there checks what happens to a panic in a program that answers requests. `cores.rs` there compares one processor with many. What whole
programs make is counted in `asterion-cli/tests/it/counts/waste.rs`, together with programs where these steps must not happen, and
`chains.rs` beside it compares joined loops with the same program for a debugger. Random programs with such loops are
made by `cargo xtask random-programs --kind chains`.

```text
cargo nextest run -p asterion-mir-simplify --locked
```
