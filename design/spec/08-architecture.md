# 08 — Compiler Architecture & IR Pipeline

## 1. Query-Based Frontend & Engine
- **[ARC-01]** The compiler is implemented in Rust as a **query-based incremental engine** (Salsa-style) shared directly by the CLI compiler (`asterion`) and the Language Server (`asterion-lsp`), separating top-level item signatures (`ItemTree`) from function bodies so body edits do not invalidate callers.
- **[ARC-02]** All frontend stages (lexing, parsing, module graph resolution, name resolution, type/effect/mode checking) SHALL be error-resilient, producing partial typed trees and diagnostics rather than aborting on the first error. Failed items are represented by poison sentinels that suppress cascading diagnostics (`[PAT-06]`):
  - A poison sentinel SHALL only be created together with a reported error, so a program containing one can never compile successfully.
  - Core containing poison SHALL NOT be lowered to MIR.
- **[ARC-03]** Syntax and IR nodes SHALL be arena-allocated (indexed IDs, `[PAT-03]`) to minimize pointer chasing. Core IR, MIR, and stored diagnostics SHALL NOT contain source positions, so whitespace and comment edits neither trigger rechecking nor leave diagnostics pointing at stale locations (`[PAT-01]`, `[PAT-12]`).
- **[ARC-04]** Every compiler diagnostic SHALL reference the normative specification rule ID (e.g., `[MOD-05]`, `[MODE-09]`) when applicable.

## 2. IR Pipeline
Compilation proceeds through four distinct layers:

```text
Source (.ast)
  │
  ▼  Lexer & Parser (per-file, isolated)
1. CST (Concrete Syntax Tree)
  │
  ▼  Name Resolution, Type/Effect Checking, Desugaring
2. Core Asterion (Explicitly Typed Functional IR)  ◄── Partly formalized in Lean 4
  │                                                ◄── Mode Checking, Reference Interpreter
  ▼  Effect Lowering, Closure Conversion, Monomorphization / Perceus RC
3. MIR (Structured Imperative IR)
  │
  ├──► Native Backend (Cranelift dev / LLVM release)
  └──► JS Backend (ES Modules + .d.ts + Source Maps)
```

## 3. Layer Responsibilities & Invariants

### 3.1 CST (Concrete Syntax Tree)
- **[ARC-05]** Preserves all tokens, whitespace, comments, and source spans losslessly for formatting (`asterion fmt`), LSP navigation, and precise diagnostics.
- **[ARC-06]** Parsing a file SHALL NOT depend on any other file or resolved imports (guaranteed by `[LEX-24]` and `[MOD-07]`).

### 3.2 Core Asterion (Typed IR)
- **[ARC-07]** Surface sugar (`if`/`else`, `for`/`while`, pipelines `|>`, labeled arguments, method calls, record updates, tagged templates, `deriving`) is completely desugared before or during lowering to Core. Trait calls become calls through explicit implementation arguments.
- **[ARC-08]** Core is an explicitly typed, effect-annotated, and mode-annotated lambda calculus. It contains:
  - functions with explicit type, row, and trait-implementation parameters, and recursion between top-level functions;
  - records, sum types, pattern matching, and variables that can be assigned;
  - `loop` with `break` and `continue`, so that loops need no recursion;
  - `perform`, `handle`, `resume`, and `defer`.
- **[ARC-09]** **Core Lint Invariant:** Core SHALL have a standalone, fast type/effect/mode verifier (`core-lint`) that can be run after every Core optimization pass (inlining, specialization, dead-code elimination) to catch compiler bugs immediately.
- **[ARC-10]** Core Asterion is the **single shared semantic boundary**: the reference interpreter and all backends start from it. The Lean model covers a subset of Core, which `design/formal/README.md` SHALL list exactly.

### 3.3 MIR (Low-Level Lowering IR)
- **[ARC-11]** MIR gives every intermediate result a name and makes evaluation order explicit. It stays structured: it has `if`, `switch`, `loop`, and labeled blocks, but no free jumps.
  - The JS backend can then emit ordinary JS control flow, and inserting reference counts works on a tree.
  - Native backends turn this structure into basic blocks themselves.
- **[ARC-12]** Lowers algebraic effects:
  - Tail-resumptive handlers lower to direct evidence-passing calls (`[EFF-15]`).
  - Handlers are matched to operations by the types in Core (`[EFF-30]`), never by looking up an effect's name at runtime. The handlers for a row variable are passed separately from those for named effects.
  - Suspending / `Async` handlers lower to fiber/stack-switching primitives (Native) or to generators driven by the JS runtime (JS).
- **[ARC-13]** Performs closure conversion (capturing environment structs, respecting `local` stack allocation where applicable); top-level `fn` definitions lower to static code pointers so closures cannot form strong reference cycles (`[MODE-30]`).
- **[ARC-14]** On the Native path, performs **full monomorphization** of generic functions, types, and trait calls (`[TYP-31]`–`[TYP-33]`); on the JS path, generic functions are shared and take trait implementations as arguments. On the Native path, also inserts Perceus reference-counting operations (`dup`, `drop`, and in-place `reuse` for `unique` values per `[MODE-10]`) with no cycle collector required (`[MODE-29]`–`[MODE-31]`), and lowers `unboxed` structs to flat memory layouts.

### 3.4 Target Backends
- **[ARC-15]** **Native Backend:** Uses Cranelift for fast development builds and tests, and LLVM for optimized release builds, with constant-space self and general/mutual tail calls (`[EXP-30]`–`[EXP-31]`). Cranelift writes object files. The LLVM backend writes LLVM IR as text and runs a pinned version of `clang`, so the compiler itself does not link LLVM. The system linker combines the results with the runtime library.
- **[ARC-16]** **JS Backend:** Emits clean ES modules (`.js`), TypeScript declarations (`.d.ts`) per `[FFI-10]`–`[FFI-11]`, and source maps (`.js.map`), erasing modes after static verification per `[MODE-28]`. Self-recursive tail calls SHALL lower directly to `while (true)` loops without trampolines (`[EXP-30]`); general/mutual tail-call optimization is not guaranteed in v1 (`[EXP-31]`).

## 4. Verification, Safety & Differential Testing
- **[ARC-17]** **Formal Model:** Core Asterion (`[ARC-08]`) SHALL be formalized in Lean 4 with machine-checked proofs of Progress, Preservation, effect safety, and mode safety (`local` non-escape, `unique` non-aliasing, `once` values used at most once). The proof of `unique` non-aliasing is still outstanding.
- **[ARC-18]** **Reference Interpreter:** A small interpreter for Core, written for clarity rather than speed, defines the expected behavior. Generated and hand-written programs SHALL give the same output in the interpreter and in every backend. Once the Lean model has an executable evaluator, it SHALL be compared with the interpreter on the subset it covers.
- **[ARC-19]** **MIR Lint Invariant:** MIR SHALL have a standalone verifier (`mir-lint`) that runs after every MIR lowering or optimization pass. It SHALL check only the invariants that hold at that stage:
  - Always: every name is defined before use and only once, labels exist, types agree, `local` non-escape, and a single owner for every `once` value.
  - After cleanup lowering: pending `defer` expressions run exactly once on every path that leaves their block, including stopped and cancelled computations (`[EXP-33]`, `[EFF-28]`).
  - After reference-count insertion (native only): Perceus `dup`/`drop` balance.
- **[ARC-20]** **Bounded Compiler Fuel:** Parsing, type unification, trait resolution, pattern exhaustiveness checking, and monomorphization (`[TYP-32]`) SHALL enforce explicit recursion and iteration limits, emitting structured diagnostics rather than overflowing the stack or hanging `asterion-lsp`.
  - Limits SHALL be fixed, documented constants that do not depend on the machine or build profile. Lowering one is a breaking change.
  - Fuel SHALL be counted within a single query, so results do not depend on what is cached.
  - When the parser reaches its limit, it SHALL keep the remaining tokens in an error node, preserving `[ARC-05]`.

## 5. Toolchain
- **[ARC-21]** **Severity:** Anything this specification forbids is an error. Warnings are for code that is valid but probably wrong, such as unreachable match arms, unused variables and imports, and costly copies. `--deny-warnings` turns them into errors. There is no way to turn a warning off globally; a single one is silenced where it occurs, by rewriting the code (for example `let _ = x`).
- **[ARC-22]** **Diagnostics:** Every diagnostic SHALL say what is wrong in plain words, point to the place, and suggest a fix where one is known. `asterion explain MODE-09` prints the rule behind it with an example.
- **[ARC-23]** **Commands:** The `asterion` program offers `new`, `check`, `build`, `run`, `test`, `fmt`, `doc`, `explain`, `debug`, `replay`, `update`, `publish`, `audit`, `schema`, and `lsp`.
- **[ARC-24]** **Formatting:** `asterion fmt` has one style and no options. Formatting SHALL NOT change the meaning of a program or lose comments, and formatting twice gives the same result as once.
- **[ARC-25]** **Reproducible builds:** The same source, lock file, and compiler version SHALL give byte-for-byte the same output.
- **[ARC-26]** **Stopping and cleanup:** When a computation is stopped (`[EFF-13]`), the operation it was waiting in returns a stop signal instead of a value. Compiled code checks for this signal after every call that can be stopped, runs its pending `defer` expressions, and passes the signal on. Both backends use this method; neither relies on C++ or JS exceptions for it.

## 6. Where Checks Happen
- **[ARC-27]** **Mode checking on Core:** Modes are checked on Core rather than on source code, because Core has fewer constructs and explicit types. Every Core node can be traced back to its source (`[PAT-01]`), so messages still point to what the user wrote. The same checker runs after Core passes as the mode part of `core-lint` (`[ARC-09]`).
- **[ARC-28]** **Order of checks:** If a function has type or effect errors, its modes are not checked, to avoid misleading follow-up messages. Errors in one function SHALL NOT prevent checking of others.
- **[ARC-29]** **Exported signatures:** MIR is mostly untyped towards the outside, but `.d.ts` files need types. MIR modules therefore carry the source-level signatures of exported declarations, so that the JS backend does not depend on Core.
