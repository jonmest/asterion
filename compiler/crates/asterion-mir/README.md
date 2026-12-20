# `asterion-mir`

`asterion-mir` is the middle form used by the native target. It lowers Core into MIR, adds
reference counts, and checks its own work before another crate turns it into machine code.

MIR is a simple, explicit program form: every intermediate result has a named local, evaluation
goes from top to bottom, and control flow uses only `if`, `switch`, loops, and labeled blocks,
with no free jumps (ARC-11). Every value is one word: a number, or the address of an object.

The crate does not read files, print, or decide memory layout. The layout and the list of runtime
functions come from `asterion-abi`.

## Where it sits

```text
Core (asterion-core)
  │  lower
  ▼
MIR
  │  verify at Stage::Lowered
  │  add_counts
  ▼
MIR with Dup and Drop
  │  verify at Stage::Counted
  ▼
asterion-codegen-native (Cranelift, x86-64 Linux)
```

The caller runs the steps in this order. The native build in `asterion-cli` does so, and checks
MIR after lowering and again after adding counts unless `ASTERION_CHECK_MIR=0`.

## How it works

1. **Lower.** `lower(&CoreProgram)` returns a `Program` or a `Problem`. Lowering turns each Core
   function into MIR locals and statements, makes static objects and values outside functions,
   and builds the entry points for `main` and tests. Hidden parameters such as type information,
   trait evidence, and effect handlers become ordinary MIR locals. A feature the target does not
   support yet returns `Problem::NotYet`; internal inconsistency returns `Problem::Broken`.
2. **Check the lowered form.** `verify(program, Stage::Lowered)` sees that names, labels, and
   local definitions are well formed, and that every local has a value wherever it is used. It
   returns a list of `Mistake` values; it does not print them.
3. **Add counts.** `add_counts` inserts `Dup` where a new owner of an object appears and `Drop`
   where an owner lets go of one. Its module comment states the whole ownership rule.
   `Ends` finds calls that never return so that the count pass and the check agree about which
   ways through a function exist.
4. **Check the counted form.** `verify(program, Stage::Counted)` repeats the checks and also
   proves that each reference is owned, handed over, or released exactly once on every way
   through the function, including around branches, loops, returns, and stopped calls.

`make_slip` deliberately breaks the counts in a test program, and exists only so tests can show
that the check and the runtime object checks find the mistake.

## Main parts

| Path | What is in it |
|---|---|
| `src/tree.rs` | The MIR data types: programs, functions, locals, statements |
| `src/values.rs` | What a `Let` gives a local, and the operators of calculations |
| `src/ownership.rs` | What each value does with references, which the counts and the check both follow |
| `src/blocks.rs` | The blocks inside a statement, and the locals that a statement or a value names |
| `src/lower/` | Core to MIR, with a file for each kind of code; start at `program.rs` |
| `src/counts/` | The reference count pass (`add.rs`) and the ownership rule it follows, the ways out of a panic, releasing early, and `slip.rs` |
| `src/ends.rs` | Which functions never return, and whether a program calls `catch_panic` |
| `src/verify/` | The structural and flow checks, and `Stage` |
| `src/print.rs` | The numbered printed form used by debug output and tests |
| `src/problem.rs` | `Problem::NotYet` for unsupported features, and `Problem::Broken` |

## What callers rely on

- `lower` either produces a valid MIR program or says why it cannot. It never silently lowers a
  feature to code that behaves differently.
- `verify(..., Stage::Lowered)` must find nothing before `add_counts` runs.
- `verify(..., Stage::Counted)` must find nothing after `add_counts`; a failure is a compiler bug,
  not a user error.
- Every statement has a number in the printed form (`ASTERION_DEBUG_MIR=1` shows it). Mistake
  messages refer to those numbers, and the count tests compare that form.

## Heads-up when changing it

- **Keep the count pass and the check in step.** Both use `Ends` for calls that never return. If
  the notion of a way through a function changes, change it in one place and make both sides use
  it.
- **A local that can hold an object must never hold a plain number.** `Class::Unknown` uses a
  runtime bit for values whose type parameter might be an object. A `Drop` would treat that word
  as an address.
- **Statements that hand a value over still leave the local owning its reference.** The count
  pass adds a `Dup` before such a statement when needed; the checker enforces the same rule from
  the other side.
- **Do not add a feature to the backend by approximation.** If lowering cannot express it yet,
  add a `Feature` and return `Problem::NotYet`, so the user sees
  `not yet on the native target: ...`.
- **Tests are written directly in MIR.** When a rule is unclear, the small hand-written programs
  in `tests/it/counts.rs` and `tests/it/verify.rs` are often the quickest explanation.

## Tests

- `tests/it/counts.rs`: expected `Dup` and `Drop` placement on hand-written functions; every
  result is also checked with `verify`.
- `tests/it/verify.rs`: broken MIR, showing that each mistake is found at the right statement.
- `tests/it/stops.rs`: counts and checks around calls that can be stopped, cells, and parameters.
- `tests/it/print.rs`: the numbered printed form and statement numbering.
- `tests/it/mir.rs`: small helpers for writing MIR by hand.

From `compiler/`:

```text
cargo nextest run -p asterion-mir --locked
```

The wider native checks run programs on both targets and compare the results; see
`docs/2-compiler.md` under “The Native Target”.
