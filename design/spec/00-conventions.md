# 00 — Conventions

## 1. How to Read This Specification
- **SHALL** and **SHALL NOT** mark requirements. **SHOULD** marks a strong recommendation, and **MAY** marks something allowed.
- Every rule has a permanent ID such as `[EFF-30]`. IDs are never reused or renumbered, so they can appear out of order. A withdrawn rule keeps its ID and is marked *Withdrawn*.
- If two rules disagree, that is a bug in the specification, and neither one wins by default.
- Examples illustrate the rules. If an example and a rule disagree, the rule is right.
- Code marked `ml` is Asterion code and SHALL follow the grammar. Function signatures without a body describe library functions.

## 2. Chapters
| Chapter | IDs | Content |
|---|---|---|
| `01-lexical.md` | LEX | Characters and tokens |
| `02-modules.md` | MOD | Files, imports, visibility, opaque types, tests |
| `03-types.md` | TYP | Types, traits, numbers, text, JSON format |
| `04-effects.md` | EFF | Effects, handlers, failure, tasks |
| `05-modes.md` | MODE | `local`, `unique`, `once` |
| `06-expressions.md` | EXP | Evaluation, patterns, calls, `defer` |
| `07-ffi.md` | FFI | Calling C and JS |
| `08-architecture.md` | ARC | Compiler structure |
| `09-grammar.md` | GRM | Syntax |
| `10-programs.md` | PRG | `main`, exit, system effects |
| `11-remote.md` | RMT | Typed calls between programs |
| `12-packages.md` | PKG | Packages, dependencies, layers |
| `13-tools.md` | TOL | Lints, tracing, debugging, recordings |

## 3. Terms
- **Block:** code between `{` and `}`. A value "belongs to" the block in which it was created.
- **Operation:** a function declared in an `effect`, such as `Http.get`.
- **Handler:** the clauses of a `handle` expression. A **handler function** is a function that takes a body and handles its effects.
- **Row:** the set of effects in a function's type, written after `/`.
- **Stop:** end a computation early because its handler did not continue it. Pending `defer` expressions run.
- **Pause:** suspend a computation whose `resume` was saved for later.
- **Cancel:** stop a task from outside.
- **Panic:** end the whole program because of a bug.
- **Task:** code started by `spawn` or `start`. A **fiber** is the way native targets run a task.
- **Consume:** use up a `unique` or `once` value, so that its variable can no longer be used.
- **Borrow:** use a `unique` value for a while without consuming it.
