# 02 — Rust Coding Standards & Determinism

Baseline conventions follow the [Google Rust Style Guide](https://google.github.io/styleguide/rustguide.html), tightened for compiler correctness and incremental reproducibility.

## 1. Error Resilience & Safety
- **[STD-01]** WHILE compiling library crates (non-test code), `unsafe` code SHALL be forbidden (`unsafe_code = "forbid"`), EXCEPT where explicitly isolated in a dedicated runtime/FFI module with a documented `// SAFETY:` invariant.
- **[STD-02]** WHILE compiling library crates (non-test code), code SHALL NOT call `unwrap()`, `expect()`, `panic!()`, `todo!()`, or `unimplemented!()` on user-controlled input; recoverable and syntactic errors SHALL produce structured diagnostics (enforcing `[ARC-02]`).
- **[STD-03]** WHERE an internal compiler invariant is truly unreachable and cannot be expressed in the type system, code SHALL use a dedicated `ice!(...)` helper or `#[expect(..., reason = "...")]` with an explicit invariant explanation, never bare `unwrap()`.

## 2. Explicitness & Exhaustiveness
- **[STD-04]** Rust source files SHALL NOT use wildcard imports (`use foo::*`), mirroring `[MOD-09]`.
- **[STD-05]** WHEN matching on IR nodes, types, modes, or effects, `match` expressions SHALL be exhaustive without catch-all `_ =>` arms unless explicitly justified.
- **[STD-06]** WHEN suppressing a compiler or Clippy lint, code SHALL use `#[expect(lint_name, reason = "...")]` rather than bare `#[allow(...)]`.

## 3. Memory, Ownership & IR Discipline
- **[STD-07]** Syntax, Core IR, and MIR nodes SHALL use typed arena indices (`Idx<T>`) rather than `Rc<T>`, `Arc<T>`, or recursive `Box<T>` pointers (enforcing `[ARC-03]`).
- **[STD-08]** Code SHALL prefer unique ownership and borrowing (`&T`, `&mut T`) over shared ownership (`Rc`, `Arc`) outside Salsa database boundaries.

## 4. Determinism & Sans-IO Compiler Core
- **[STD-09]** Compiler crates SHALL NOT use `std::collections::HashMap` or `std::collections::HashSet`.
- **[STD-10]** WHERE unordered O(1) lookup is needed without exposing iteration order, code SHALL use `rustc_hash::FxHashMap` / `FxHashSet` and SHALL NOT iterate over them when order affects diagnostics, IR, or codegen.
- **[STD-11]** WHERE map or set iteration order is observable, code SHALL use `indexmap::IndexMap` / `IndexSet` or `std::collections::BTreeMap` / `BTreeSet`.
- **[STD-12]** Non-driver crates SHALL NOT access `std::fs`, `std::env`, or `std::time::SystemTime`; all external state SHALL enter through `asterion-db` VFS inputs (enforcing `[ARC-01]`).
- **[STD-13]** Non-driver crates SHALL NOT write to stdout/stderr (`println!`, `eprintln!`, `dbg!`); diagnostics SHALL return data structures and operational logs SHALL use `tracing`.
- **[STD-14]** Salsa query crates (`asterion-db`, `asterion-check`) SHALL NOT store hidden mutable state (`Cell`, `RefCell`, `Mutex`, `OnceLock`) that bypasses query dependency tracking.

## 5. Spec Traceability
- **[STD-15]** WHEN emitting a compiler diagnostic tied to a normative rule, the diagnostic constructor SHALL accept a typed `SpecRule` variant from `asterion-spec`, never a raw string code (enforcing `[ARC-04]`).
