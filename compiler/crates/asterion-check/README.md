# `asterion-check`

`asterion-check` finds out the types of resolved Asterion code, and reports code whose types,
effects, modes, or patterns do not fit.

It takes declarations after name resolution, checks them one at a time against the signatures of
the program and its trait implementations, and returns the facts that later stages need: the type
of every expression, pattern, and local; the function and trait evidence chosen at each call; and
the effects that each piece of code can have.

It is a pure library. It does not read files, print, or keep state between declarations. It uses
`regex-syntax` to check the text of a `regex"..."` pattern that has no values (PRG-51).

## Where it sits

```text
resolved code (asterion-resolve)
  + names, signatures, and trait implementations
        │
        ▼  asterion-check
Checked facts + diagnostics
        │
        ▼  asterion-compile turns them into Core
```

The entry points are `check_signature`, which checks the types written in a declaration, and
`check_body`, which checks the code inside it. Whole-program checks such as `endless_types`,
`circular_values`, and `check_main` live in `program/` and are called by `asterion-compile` after
the individual declarations.

## How it works

1. **Check a signature.** `declaration::check_signature` reads the types written in a signature,
   checks their bounds, and checks the shape of traits, implementations, effects, and foreign
   functions. It reports problems but produces no checked code.
2. **Check one body.** `types/mismatch/rounds.rs` has `check_body`, which walks a resolved body with a `Context` that answers
   "what does this name mean?" and "what is the signature of that declaration?". It creates types
   in `Types`, fills in unknown types with a `Unifier`, and records what it finds in a `Checked`
   side table keyed by `ExprId`, `PatternId`, and `LocalId`. If code needs a type that only code
   after it says, the round goes on without it, and `check_body` starts again with what the whole
   body said about that place (TYP-41). A body without such a place is checked once.
3. **Check across the program.** The separate functions in `program/` find facts that cannot be
   seen in one declaration: top-level values that need themselves, types that would grow without
   end, the requirements on `main`, and the shapes of data that crosses foreign code.

An error is recorded as a diagnostic and marked with `ErrorReported`. Checking continues after it,
so independent mistakes are all reported, but code that depends on the failed part is skipped
rather than causing a chain of follow-on messages.

## Main parts

| Path | What is in it |
|---|---|
| `src/checker.rs` | The state of checking one declaration |
| `src/declaration.rs` | `check_signature` for declarations and their types |
| `src/checked.rs` | `Checked`: the facts produced for later stages |
| `src/context.rs` | What the checker may ask about the rest of the program |
| `src/code/` | One part for each kind of expression and statement; start at `expressions.rs` |
| `src/types/` | Complete types, written types, unification, effect rows, and type messages; `mismatch/rounds.rs` has `check_body` |
| `src/matches/` | Whether a `match` covers every case and finds unreachable cases |
| `src/traits/` | Implementations, bounds, associated types, and trait evidence |
| `src/modes/` | `local` and `kept`: what may be kept, and closures that use it |
| `src/program/` | Checks and facts that need all declarations together |

A closure that shares a `mut` variable while it can change has the effect `Mutate` for that variable
(EFF-59). `code/closures/shared.rs` finds these variables from the order of the code, and
`code/closures/mutate.rs` puts them into the effects of the closure as `Ty::Shared`. The effect ends at
the function or closure that declares the variable.

## What later stages rely on

For code with no errors, every expression, pattern, and local has a complete type in `Checked`;
no inference variable is left over. Calls record which function was chosen, what its type
arguments are, and the trait evidence it needs, in the order in which the bounds are written.
Diagnostics are data: a rule ID, a place, and text. Formatting belongs to `asterion-render`.

`Ty::Shared` is never in `Checked`: it is left out when the types are finished. So **later stages do not
see that a closure shares a variable from its effects**, and may not join, move, or leave out the call
of a function value because its effects are empty.

Checking a body depends only on the signatures and implementations of the rest of the program,
never on another body. A change inside one function therefore cannot change what is found in
another one.

## Heads-up when changing it

- **Keep checking isolated.** If a body check starts needing facts from another body, the
  per-declaration boundary is broken.
- **Report a root cause once.** Failed types carry `Ty::Error` and failed evidence carries
  `Evidence::Error`. Use those markers to suppress messages that only repeat an earlier mistake.
- **Modes come last.** If a declaration has type or effect errors, its modes are not checked
  (ARC-28), to avoid misleading messages.
- **Limits are part of the language.** `types/limits.rs` bounds work that could otherwise grow
  without end (ARC-20). Lowering a limit can break programs, so change it on purpose.
- **Messages are diagnostics, not strings.** Each check returns `Report` values through
  `Diagnostics`, naming its rule with `SpecRule`.

## Tests

The integration tests build the standard library once and check small programs written as text.

- `tests/cases/valid.txt` and `traits_valid.txt`: programs that must check with no problems.
- `tests/cases/*.txt`: programs with mistakes. `tests/it/cases.rs` compares their diagnostics
  with the snapshots in `tests/it/snapshots/`.
- `tests/it/results.rs`: checks the facts in `Checked`, including that valid programs have every
  type filled in and that type inference chooses the expected types.
- `tests/it/project.rs` is the small harness that parses, resolves, and checks a test program.

From `compiler/`:

```text
cargo nextest run -p asterion-check --locked
```

A snapshot change is a change to expected behavior: inspect it with `cargo insta review` and do
not accept it without understanding why it changed.
