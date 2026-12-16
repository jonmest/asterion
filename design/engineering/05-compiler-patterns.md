# 05 — Compiler Implementation Patterns

Proven compiler engineering patterns for incremental speed, maintainability, and robustness across `compiler/crates/`.

## 1. Incremental & Memory Architecture
- **[PAT-01]** **Span-Insensitive IRs (Salsa Early Cutoff):** Core IR and MIR nodes SHALL NOT embed raw source spans, so comment and whitespace edits produce bit-for-bit identical IRs and cut off downstream Salsa queries.
  - Spans SHALL live in side tables (`SourceMap` indexed by node ID), produced by a separate query that checking and lowering queries do not read.
  - Node IDs SHALL be numbered separately within each top-level item, and items SHALL be identified by name rather than position, so adding or editing one item does not renumber others.
- **[PAT-02]** **Signature / Body Separation (`ItemTree`):** `asterion-db` SHALL index top-level item outlines and signatures (`[TYP-16]`) in a separate Salsa query from bodies, so edits inside a function body or `let` initializer invalidate only that item's check query.
- **[PAT-03]** **Compact Arena Indices & Interning:** Typed arena indices (`Idx<T>`) SHALL wrap `NonZeroU32` (preserving 4-byte `Option<Idx<T>>` niche layout), and all identifiers SHALL be interned as `u32` `Symbol`s. Symbol numbers depend on the order files are processed, so they SHALL NOT determine the order of diagnostics, IR, or generated code; order by the text instead (`[STD-11]`).
- **[PAT-04]** **Hot IR Size Budgets:** Node enums SHALL have compile-time size limits on 64-bit hosts: 24 bytes for syntax nodes and 32 bytes for Core and MIR nodes. Larger payloads are moved to their own arena; spans, doc comments, and attributes live in side tables.
- **[PAT-05]** **Event-Based Parser:** `asterion-syntax` SHALL separate parsing (recursive descent + Pratt precedence emitting a flat `Vec<Event>`) from lossless CST construction to keep error recovery and synchronization clean.

## 2. Maintainability & Debuggability
- **[PAT-06]** **First-Class Poison Sentinels:** Resolution and type/effect/mode checking SHALL represent failed items with poison sentinels (`Ty::Error`, `Expr::Error`, `EffectRow::Error`, `Mode::Error`) that unify silently with any expectation and suppress cascading diagnostics (`[ARC-02]`).
  - Constructing a sentinel SHALL require a proof token (`ErrorReported`) that only emitting an error diagnostic returns.
  - `core-lint` SHALL accept sentinels and check the rest of the tree. `mir-lint` SHALL reject them.
- **[PAT-07]** **Textual Round-Trip for Core & MIR:** `asterion-core` and `asterion-mir` SHALL each provide a deterministic pretty-printer and a textual parser, so lowering, reference counting, and backend passes can be unit-tested directly without invoking the frontend. The Core format is also what the Lean evaluator reads, once there is one.
- **[PAT-08]** **Schema-Driven Codegen:** `SyntaxKind`, typed CST/AST wrappers, and keyword tables SHALL be generated from declarative schemas via `cargo xtask codegen` (`[WS-11]`, `[GRD-08]`). `SpecRule` constants SHALL be generated from the rule IDs in `design/spec/*.md`, which are their only source (`[GRD-07]`).
- **[PAT-09]** **Pure Passes Over Explicit Contexts:** Compiler passes SHALL be structured as pure functions over immutable inputs returning immutable outputs and diagnostics, avoiding monolithic mutable `CompilerState` structs.

## 3. Robustness & Diagnostics
- **[PAT-10]** **Pass-Boundary IR Verifiers:** Both `asterion-core` (`core-lint`, `[ARC-09]`) and `asterion-mir` (`mir-lint`, `[ARC-19]`) SHALL provide fast standalone verifiers executed automatically after every pass in debug and test builds (`[GRD-11]`). `mir-lint` SHALL be told which stage the MIR has reached, so it checks only the invariants that apply.
- **[PAT-11]** **Explicit Fuel & Depth Limits:** The limits required by `[ARC-20]` SHALL be defined together in one module and passed explicitly to each pass, never kept in global or thread-local counters.
- **[PAT-12]** **Structured Diagnostics Decoupled from Rendering:** `asterion-diag` SHALL represent diagnostics as pure structured data (`SpecRule`, primary location, secondary labels, notes, machine-applicable fix-its) independent of CLI ANSI or LSP rendering.
  - Locations and fix-its from name resolution onward SHALL refer to nodes through an `Anchor` (item plus node ID, defined in `asterion-span`), never to raw spans. Drivers resolve anchors to current source positions through the `SourceMap` when displaying them.
  - Lexer and parser diagnostics MAY use raw spans, because they are recomputed whenever the file's text changes.

## 4. Effects, Cleanup & Memory
- **[PAT-13]** **How effects are compiled:** MIR lowering decides for each function, based on its row:
  - Handlers are passed as hidden parameters, one per named effect, plus one bundle for a row variable (`[ARC-12]`, `[EFF-30]`).
  - Clauses that end in `resume(x)` become direct calls.
  - Functions that cannot be paused are compiled as ordinary functions. Functions that can be paused become generators on JS and run on fibers on native. A function with a row variable gets both versions on JS, where needed.
- **[PAT-14]** **Stop signals:** Calls that can be stopped return either a value or the stop signal (`[ARC-26]`). Lowering makes the check and the cleanup path explicit in MIR, so `mir-lint` can verify that every exit runs its pending `defer` expressions.
- **[PAT-15]** **Order of MIR passes:** lower from Core, then effects, cleanup, closures, specialization of generics (native), optimization, reference counting (native), and finally reuse of memory. Each pass states what it requires and guarantees, as a stage that `mir-lint` knows.
- **[PAT-16]** **Reference counts:** Counts use an ordinary and a thread-safe form. A value changes to the thread-safe form when it is captured by a task, sent through a channel, or passed to a handler outside the task, together with everything it refers to.

## 5. Adding a Language Feature
- **[PAT-17]** A feature goes through the layers in order, and each layer is tested before the next one starts: rule and examples in the spec, grammar and parser, resolution, checking, Core and `core-lint`, interpreter, MIR, and JS and native backends. A feature that stops halfway is rejected by the checker with "not supported yet", and never reaches a backend by accident.
