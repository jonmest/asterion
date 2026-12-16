# 02 — Rust Coding Standards & Determinism

Baseline conventions follow the [Google Rust Style Guide](https://google.github.io/styleguide/rustguide.html), tightened for compiler correctness and incremental reproducibility.

## 1. Error Resilience & Safety
- **[STD-01]** `unsafe` code SHALL be forbidden in the whole `compiler/` workspace, without exceptions. It is allowed only in `runtime/native/`, where each block SHALL have a `// SAFETY:` comment saying why it is correct, and where tests SHALL also run under Miri as far as Miri supports them.
- **[STD-02]** Non-test code in the compiler SHALL NOT contain anything that can crash on purpose or by accident: `unwrap()`, `expect()`, `panic!()`, `unreachable!()`, `todo!()`, `unimplemented!()`, or `[ ]` indexing into slices and strings. Problems in user code produce diagnostics (enforcing `[ARC-02]`). The one exception is `Arena` in `asterion-span`: using an index with the wrong arena is a compiler bug, and returning an `Option` there would burden every pass.
- **[STD-03]** WHERE an internal invariant cannot be expressed in the type system, code SHALL use `ice!(...)` from `asterion-diag` with an explanation. It reports an internal compiler error with a request to file a bug, and lets the rest of the compiler continue with a poison value. It does not panic.

## 2. Explicitness & Exhaustiveness
- **[STD-04]** Rust source files SHALL NOT use wildcard imports (`use foo::*`), mirroring `[MOD-09]`.
- **[STD-05]** WHEN matching on IR nodes, types, modes, or effects, `match` expressions SHALL be exhaustive without catch-all `_ =>` arms unless explicitly justified.
- **[STD-06]** WHEN suppressing a compiler or Clippy lint, code SHALL use `#[expect(lint_name, reason = "...")]` rather than bare `#[allow(...)]`.

## 3. Memory, Ownership & IR Discipline
- **[STD-07]** Syntax, Core IR, and MIR nodes SHALL use typed arena indices (`Idx<T>`) rather than `Rc<T>`, `Arc<T>`, or recursive `Box<T>` pointers (enforcing `[ARC-03]`).
- **[STD-08]** Code SHALL prefer unique ownership and borrowing (`&T`, `&mut T`) over shared ownership (`Rc`, `Arc`) outside Salsa database boundaries.

## 4. Determinism & Sans-IO Compiler Core
- **[STD-09]** Compiler crates SHALL NOT use `HashMap` or `HashSet` from `std` or `rustc_hash` directly.
- **[STD-10]** WHERE fast unordered lookup is needed, code SHALL use `UnorderedMap` or `UnorderedSet` from `asterion-span`. They have no way to iterate, so their order cannot leak into diagnostics, IR, or generated code. No lint could check this reliably, so the type does.
- **[STD-11]** WHERE map or set iteration order is observable, code SHALL use `indexmap::IndexMap` / `IndexSet` or `std::collections::BTreeMap` / `BTreeSet`.
- **[STD-12]** Non-driver crates SHALL NOT access `std::fs`, `std::env`, or `std::time::SystemTime`; all external state SHALL enter through `asterion-db` VFS inputs (enforcing `[ARC-01]`).
- **[STD-13]** Non-driver crates SHALL NOT write to stdout/stderr (`println!`, `eprintln!`, `dbg!`); diagnostics SHALL return data structures and operational logs SHALL use `tracing`.
- **[STD-14]** Compiler passes and Salsa queries SHALL NOT store hidden mutable state (`Cell`, `RefCell`, `Mutex`, `OnceLock`, statics, thread-locals) that bypasses dependency tracking. A pass MAY use ordinary `&mut` values that it owns.

## 5. Spec Traceability
- **[STD-15]** WHEN emitting a compiler diagnostic tied to a normative rule, the diagnostic constructor SHALL accept a typed `SpecRule` constant from `asterion-spec`, never a raw string code (enforcing `[ARC-04]`).

## 6. Strict Typing
- **[STD-16]** Every kind of ID, index, or number with a meaning SHALL have its own type (`ExprId`, not `u32`). Constructing one SHALL be possible only where it is valid.
- **[STD-17]** Errors SHALL be enums that say what went wrong, never `String` or `Box<dyn Error>`. `xtask` is exempt.
- **[STD-18]** Public functions SHALL NOT take `bool` parameters; use a two-variant enum, so that calls are readable. Types SHALL make invalid combinations impossible rather than check for them: two fields that are only set together belong in one `Option` of a struct.
- **[STD-19]** `as` conversions are forbidden. Use `From`, `TryFrom`, or a named function.
- **[STD-20]** Text shown to users SHALL come from `Display` implementations or diagnostic templates, never from `{:?}`.

## 7. Size & Structure
- **[STD-21]** A function does one thing. Limits: 60 lines, 5 parameters, 5 levels of nesting, and a cognitive complexity of 15. A source file has at most 500 lines without tests. Large `match` expressions over IR nodes stay small by calling one function per case.
- **[STD-22]** Everything is private unless another module needs it, and `pub(crate)` unless another crate does. Every `pub` item has a doc comment saying what it is for.
- **[STD-23]** Comments explain why, not what. Code that implements a rule names it: `// [MODE-34]`.
- **[STD-24]** The third time the same logic is written, it is shared. Before that, a little repetition is better than the wrong abstraction. Traits are introduced when there are two real implementations, not before.
- **[STD-25]** Dead code, commented-out code, and unused options are deleted.
