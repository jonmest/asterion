# `asterion-mir`

`asterion-mir` holds MIR, the middle form used by the native target: its types, its printed form,
and the facts about it that the lowering, the counts, and the check all need. The steps that make
and change MIR are in other crates (below).

MIR is a simple, explicit program form: every intermediate result has a named local, evaluation
goes from top to bottom, and control flow uses only `if`, `switch`, loops, and labeled blocks,
with no free jumps (ARC-11). Every value is one word: a number, or the address of an object.

The crate does not read files, print, or decide memory layout. The layout and the list of runtime
functions come from `asterion-abi`. It depends on nothing else.

## Where it sits

```text
Core (asterion-core)
  │  asterion-mir-lower: lower
  ▼
MIR
  │  asterion-mir-verify: verify at Stage::Lowered
  │  asterion-mir-simplify: simplify, then in_place
  │  asterion-mir-counts: add_counts, release_early
  ▼
MIR with Dup and Drop
  │  asterion-mir-verify: verify at Stage::Counted
  ▼
asterion-codegen-native (Cranelift, x86-64 Linux)
```

The caller runs the steps in this order. The native build in `asterion-cli` does so, and checks
MIR after lowering, after simplifying and changing arrays in place, and again after adding counts unless
`ASTERION_CHECK_MIR=0`. Each step crate
uses this one and no other step crate (the tests of the counts use the check).

## Main parts

| Path | What is in it |
|---|---|
| `src/tree.rs` | The MIR data types: programs, functions, locals, statements |
| `src/values.rs` | What a `Let` gives a local, and the operators of calculations |
| `src/names.rs` | What a debugger shows of a program: the names of functions, variables, and types. Only a program for a debugger has them |
| `src/print.rs`, `src/calculations.rs` | The numbered printed form used by debug output and tests |
| `src/ownership.rs` | What each value does with references, which the counts and the check both follow |
| `src/blocks.rs` | The blocks inside a statement, and the locals that a statement or a value names |
| `src/ends.rs` | Which functions never return, and what a panic can end: the program, a `catch_panic`, or a request |

The shared facts are what keeps the counts and the check in step: they follow one rule, written
once, in `ownership.rs` and `ends.rs`.

## What callers rely on

- Every statement has a number in the printed form (`ASTERION_DEBUG_MIR=1` shows it). Mistake
  messages of the check refer to those numbers, and the count tests compare that form.
- `Ends` and `ownership` say the same thing to the counts and to the check, so that they agree on
  which ways through a function exist and on who owns a reference.

## Heads-up when changing it

- **Keep the count pass and the check in step.** Both use `Ends` for calls that never return. If
  the notion of a way through a function changes, change it in one place and make both sides use
  it.
- **A local that can hold an object must never hold a plain number.** `Class::Unknown` uses a
  runtime bit for values whose type parameter might be an object. A `Drop` would treat that word
  as an address.
- **Tests are written directly in MIR.** When a rule is unclear, the small hand-written programs
  in `tests/it/counts.rs` and `tests/it/verify.rs` of `asterion-mir-counts` are often the quickest
  explanation.

## Tests

- `tests/it/print.rs`: the numbered printed form and statement numbering.

The tests of the counts and of the check are in `asterion-mir-counts`, and those of the loops in
`asterion-mir-lower`. From `compiler/`:

```text
cargo nextest run -p asterion-mir --locked
```

The wider native checks run programs on both targets and compare the results; see
`docs/2-compiler.md` under “The Native Target”.
