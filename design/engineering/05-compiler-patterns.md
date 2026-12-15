# 05 — Compiler Implementation Patterns

Proven compiler engineering patterns for incremental speed, maintainability, and robustness across `compiler/crates/`.

## 1. Incremental & Memory Architecture
- **[PAT-01]** **Span-Insensitive IRs (Salsa Early Cutoff):** Core IR and MIR nodes SHALL NOT embed raw source spans, so comment and whitespace edits produce bit-for-bit identical IRs and cut off downstream Salsa queries.
  - Spans SHALL live in side tables (`SourceMap` indexed by node ID), produced by a separate query that checking and lowering queries do not read.
  - Node IDs SHALL be numbered separately within each top-level item, and items SHALL be identified by name rather than position, so adding or editing one item does not renumber others.
- **[PAT-02]** **Signature / Body Separation (`ItemTree`):** `asterion-db` SHALL index top-level item outlines and signatures (`[TYP-16]`) in a separate Salsa query from bodies, so edits inside a function body or `let` initializer invalidate only that item's check query.
- **[PAT-03]** **Compact Arena Indices & Interning:** Typed arena indices (`Idx<T>`) SHALL wrap `NonZeroU32` (preserving 4-byte `Option<Idx<T>>` niche layout), and all identifiers SHALL be interned as `u32` `Symbol`s. Symbol numbers depend on the order files are processed, so they SHALL NOT determine the order of diagnostics, IR, or generated code; order by the text instead (`[STD-11]`).
- **[PAT-04]** **Hot IR Size Budgets:** Core syntax, Core IR, and MIR node enums SHALL enforce explicit upper bounds via compile-time `const _: () = assert!(size_of::<T>() <= N);` checks; cold metadata (spans, doc comments, attributes) SHALL live in side tables.
- **[PAT-05]** **Event-Based Parser:** `asterion-syntax` SHALL separate parsing (recursive descent + Pratt precedence emitting a flat `Vec<Event>`) from lossless CST construction to keep error recovery and synchronization clean.

## 2. Maintainability & Debuggability
- **[PAT-06]** **First-Class Poison Sentinels:** Resolution and type/effect/mode checking SHALL represent failed items with poison sentinels (`Ty::Error`, `Expr::Error`, `EffectRow::Error`, `Mode::Error`) that unify silently with any expectation and suppress cascading diagnostics (`[ARC-02]`).
  - Constructing a sentinel SHALL require a proof token (`ErrorReported`) that only emitting an error diagnostic returns.
  - `core-lint` SHALL accept sentinels and check the rest of the tree. `mir-lint` SHALL reject them.
- **[PAT-07]** **Textual Round-Trip for Core & MIR:** `asterion-core` and `asterion-mir` SHALL each provide a deterministic pretty-printer and a textual parser so lowering, Perceus RC, and backend passes can be unit-tested directly without invoking the frontend.
- **[PAT-08]** **Schema-Driven Codegen:** `SyntaxKind`, typed CST/AST wrappers, and keyword tables SHALL be generated from declarative schemas via `cargo xtask codegen` (`[WS-11]`, `[GRD-08]`). `SpecRule` enums SHALL be generated from the rule IDs in `design/spec/*.md`, which are their only source (`[GRD-07]`).
- **[PAT-09]** **Pure Passes Over Explicit Contexts:** Compiler passes SHALL be structured as pure functions over immutable inputs returning immutable outputs and diagnostics, avoiding monolithic mutable `CompilerState` structs.

## 3. Robustness & Diagnostics
- **[PAT-10]** **Pass-Boundary IR Verifiers:** Both `asterion-core` (`core-lint`, `[ARC-09]`) and `asterion-mir` (`mir-lint`, `[ARC-19]`) SHALL provide fast standalone verifiers executed automatically after every pass in debug and test builds (`[GRD-11]`). `mir-lint` SHALL be told which stage the MIR has reached, so it checks only the invariants that apply.
- **[PAT-11]** **Explicit Fuel & Depth Limits:** The limits required by `[ARC-20]` SHALL be defined together in one module and passed explicitly to each pass, never kept in global or thread-local counters.
- **[PAT-12]** **Structured Diagnostics Decoupled from Rendering:** `asterion-diag` SHALL represent diagnostics as pure structured data (`SpecRule`, primary location, secondary labels, notes, machine-applicable fix-its) independent of CLI ANSI or LSP rendering.
  - Locations and fix-its from name resolution onward SHALL refer to nodes through an `Anchor` (item plus node ID, defined in `asterion-span`), never to raw spans. Drivers resolve anchors to current source positions through the `SourceMap` when displaying them.
  - Lexer and parser diagnostics MAY use raw spans, because they are recomputed whenever the file's text changes.
