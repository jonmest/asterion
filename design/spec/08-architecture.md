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
  ▼  Name Resolution, Desugaring, Bidirectional Type/Effect/Mode Checking
2. Core Asterion (Explicitly Typed Functional IR)  ◄── Formalized in Lean 4
  │
  ▼  Effect Lowering, Closure Conversion, Monomorphization / Perceus RC
3. MIR (Mid-Level Imperative / ANF IR)
  │
  ├──► Native Backend (Cranelift dev / LLVM release)
  └──► JS Backend (ES Modules + .d.ts + Source Maps)
```

## 3. Layer Responsibilities & Invariants

### 3.1 CST (Concrete Syntax Tree)
- **[ARC-05]** Preserves all tokens, whitespace, comments, and source spans losslessly for formatting (`asterion fmt`), LSP navigation, and precise diagnostics.
- **[ARC-06]** Parsing a file SHALL NOT depend on any other file or resolved imports (guaranteed by `[LEX-24]` and `[MOD-07]`).

### 3.2 Core Asterion (Typed IR)
- **[ARC-07]** Surface sugar (`if`/`else`, `for`/`while`, pipelines `|>`, labeled arguments, record updates, tagged templates, `deriving`, trait method dispatch) is completely desugared before or during lowering to Core.
- **[ARC-08]** Core is an explicitly typed, effect-annotated, and mode-annotated lambda calculus with ADTs, pattern matching, `perform`, `handle`, and `defer`.
- **[ARC-09]** **Core Lint Invariant:** Core SHALL have a standalone, fast type/effect/mode verifier (`core-lint`) that can be run after every Core optimization pass (inlining, specialization, dead-code elimination) to catch compiler bugs immediately.
- **[ARC-10]** Core Asterion is the **single shared semantic boundary** between the Native and JS backends, and corresponds 1-to-1 with the Lean 4 formal specification.

### 3.3 MIR (Low-Level Lowering IR)
- **[ARC-11]** Flattens nested Core expressions into explicit control flow (basic blocks / ANF) with explicit temporary bindings.
- **[ARC-12]** Lowers algebraic effects:
  - Tail-resumptive handlers lower to direct evidence-passing calls (`[EFF-15]`).
  - Suspending / `Async` handlers lower to fiber/stack-switching primitives (Native) or state-machine CPS / Promises (JS).
- **[ARC-13]** Performs closure conversion (capturing environment structs, respecting `local` stack allocation where applicable); top-level `fn` definitions lower to static code pointers so closures cannot form strong reference cycles (`[MODE-30]`).
- **[ARC-14]** Performs **full monomorphization** of generic functions, types, and trait calls (`[TYP-31]`–`[TYP-33]`). On the Native path, inserts Perceus reference-counting operations (`dup`, `drop`, and in-place `reuse` for `unique` values per `[MODE-10]`) with no cycle collector required (`[MODE-29]`–`[MODE-31]`), and lowers `unboxed` structs to flat memory layouts.

### 3.4 Target Backends
- **[ARC-15]** **Native Backend:** Emits Cranelift IR for fast incremental dev builds and tests, and LLVM IR for optimizing release builds, guaranteeing constant-space self and general/mutual tail calls via backend tail-call conventions (`[EXP-30]`–`[EXP-31]`).
- **[ARC-16]** **JS Backend:** Emits clean ES modules (`.js`), TypeScript declarations (`.d.ts`) per `[FFI-10]`–`[FFI-11]`, and source maps (`.js.map`), erasing modes after static verification per `[MODE-28]`. Self-recursive tail calls SHALL lower directly to `while (true)` loops without trampolines (`[EXP-30]`); general/mutual tail-call optimization is not guaranteed in v1 (`[EXP-31]`).

## 4. Verification, Safety & Differential Testing
- **[ARC-17]** **Formal Model:** Core Asterion (`[ARC-08]`) SHALL be formalized in Lean 4 with machine-checked proofs of Progress, Preservation, effect safety, and mode safety (`local` non-escape, `unique` non-aliasing, `once` values used at most once). The proof of `unique` non-aliasing is still outstanding.
- **[ARC-18]** **Reference Oracle:** The executable Lean 4 typechecker and small-step evaluator serve as a reference oracle; property-based differential tests generate random Core programs and assert agreement between the Rust compiler and the Lean 4 model.
- **[ARC-19]** **MIR Lint Invariant:** MIR SHALL have a standalone verifier (`mir-lint`) that runs after every MIR lowering or optimization pass. It SHALL check only the invariants that hold at that stage:
  - Always: ANF/CFG well-formedness, block terminators, `local` non-escape, and a single owner for every `once` value.
  - After cleanup lowering: pending `defer` expressions run exactly once on every path that leaves their block, including stopped and cancelled computations (`[EXP-33]`, `[EFF-28]`).
  - After reference-count insertion (native only): Perceus `dup`/`drop` balance.
- **[ARC-20]** **Bounded Compiler Fuel:** Parsing, type unification, trait resolution, pattern exhaustiveness checking, and monomorphization (`[TYP-32]`) SHALL enforce explicit recursion and iteration limits, emitting structured diagnostics rather than overflowing the stack or hanging `asterion-lsp`.
  - Limits SHALL be fixed, documented constants that do not depend on the machine or build profile. Lowering one is a breaking change.
  - Fuel SHALL be counted within a single query, so results do not depend on what is cached.
  - When the parser reaches its limit, it SHALL keep the remaining tokens in an error node, preserving `[ARC-05]`.
