# `asterion-core`

`asterion-core` defines Core: the smaller, explicit form of Asterion that every target starts
from (ARC-10).

The front end lowers checked code into Core, and each target turns Core into JavaScript or
machine code. Core has no source positions, no methods, no pipes, no implicit conversions, and
no shorthand whose meaning depends on target details. Its evaluation order is the order in which
its steps are written.

This crate defines Core's data, operations on whole Core programs, and shared helper facts. It
does not parse, check, or generate code.

## What Core contains

- **A `Program`:** functions, values outside functions, foreign functions, traits and
  implementations, tests, and the start of `main` with the failures that can end it. It also
  records `Async` and which system effects have waiting handlers, plus the type declarations that
  targets need to lay values out in memory.
- **Bodies:** expressions, patterns, variables, and steps stored in arenas. Functions carry their
  type parameters, trait needs, fixed associated types, effects, and parameters.
- **Explicit types:** numbers, floats, `Bool`, text, tuples, arrays, records and variants,
  function types, effect rows, and associated types. Types are names and structure, not checker
  inference variables.
- **Explicit evidence:** a call records the type arguments and trait evidence it needs.
  Implementations list their functions, chosen associated types, and required traits.
- **Explicit effects:** handlers and operation calls appear as ordinary Core expressions, so
  targets do not have to rediscover which code is effectful.
- **Shared built-ins:** operations that both targets implement as runtime calls, such as
  arithmetic checks, text operations, array operations, and async operations.

## What the crate provides beyond the tree

- **Reachability and pruning (`used.rs`).** `Reach` finds what starts from `main` or from tests.
  `Program::for_main` and `Program::for_tests` keep only what is reachable, so a target does not
  compile the whole standard library.
- **Ways through a program (`links.rs`).** `Program::links` has what each declaration leads to, and
  `Links::ways` the shortest ways from `main`, the tests, or other places. Whoever asks says which
  steps are allowed, such as those between packages (PKG-11).
- **Functions of traits for each type (`copies.rs`).** `with_functions_for_types` copies a function
  with a body in a trait for each implementation that a call knows, so that it costs what code for
  this type costs (TYP-70). Functions with bounds for numbers or for `Iter` get copies as well
  (TYP-84), and what the traits for numbers leave open is decided there (`copies/of_number.rs`). It
  runs before the two steps below, which look at the copies.
- **Closures at the call (`copies/closures.rs`).** `with_closures_in_place` puts a function that calls a
  function it gets at the call, where the call says which function it gets (TYP-84). The native target runs it
  before MIR, so a closure that is kept in an object or passed on is already inlined; the MIR simplifier does
  the rest.
- **States of `fold` (`copies/closures/states.rs`).** `with_states_in_place` puts `fold`, and functions like it,
  where they are called, if their state can have an array or text in it (EXP-07).
- **Known declarations (`whole/known.rs`).** `Program::known` has the declarations of the library that
  targets treat in a special way, such as the loops over an `Array` or a `Range`, and what goes through one (`whole/loops.rs`). Whoever makes Core
  fills it; no target looks for a name.
- **What is closed (`ty/closing.rs`).** `Declarations::closing` says what in the values of a type is closed as soon as
  nobody has it any more, such as a file. Arrays of these share nothing (decision 0121).
- **Changes in place (`in_place.rs`).** Finds variables and changes where a target may safely change
  an array, a map, or a text in place instead of copying it, and records the reasons when it cannot
  for an array (EXP-07, TYP-91, TYP-92). It knows only built-in functions, so `in_place/inlined.rs`
  first puts the code of `insert`, `update`, and other functions of the library that end in such a
  change into the step that calls them. `positions.rs` gives a position that is calculated twice in a step one name, and
  `branches.rs` and `chains.rs` write branches and several
  changes in one step as single changes.
- **Loops over maps (`whole/maps.rs`).** `with_loops_over_leaves` writes a `for` over a map or a set as
  a loop over the arrays of its leaves, for both targets (TYP-91).
- **Calls that end a function (`calls/tail.rs`).** `Body::tail_calls` finds the calls that a function
  ends with to run itself again, which both targets turn into a loop (EXP-30).
- **Top-level order (`values.rs`).** `with_ordered_values` puts values outside functions after
  values they need, while keeping unrelated values in their original order (PRG-04).
  `with_constant_functions` makes a function without parameters that is pure, cannot panic, ends,
  holds no cell, and makes a small value a value outside functions, so that every direct call reads
  it (EFF-06).
- **Foreign shapes (`foreign.rs`).** What values crossing to foreign code and back must look
  like, with checking rules for targets.
- **Display (`display.rs`).** A text form for debugging and for tests that compare generated Core;
  it is not part of the language contract.
- **Built-in names (`built_in.rs`).** The shared enumeration of runtime operations.

## Heads-up when changing it

- **Every backend consumes Core.** A change to Core's meaning or shape usually needs a matching
  change in `asterion-js`, `asterion-mir-lower`, their tests, and often the specification.
- **Keep targets out of the data.** Do not add JavaScript names, Cranelift types, or machine
  assumptions. Target-specific details belong in the backend crates; shared operations belong in
  `built_in.rs`.
- **No source places.** If a target needs to report a failure at a user place, the place is
  passed as data when the failure happens; Core itself does not carry source positions.
- **Reachability is part of the output contract.** A target may assume `for_main` or
  `for_tests` removed everything unreachable from its entry points.
- **In-place markers are permissions, not commands.** Both targets and the runtime must follow
  the conditions that `in_place.rs` checks. Weakening them would let a program change an array
  another reference still sees.

## Tests

This crate has few tests of its own; its behavior is exercised through `asterion-compile`'s
Core tests and `asterion-js`'s generated JavaScript tests, and the two-target comparison in
`asterion-cli`. From `compiler/`:

```text
cargo nextest run -p asterion-core --locked
cargo nextest run -p asterion-compile --locked
```
