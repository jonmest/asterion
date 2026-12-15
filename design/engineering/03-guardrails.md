# 03 — Deterministic Checks & Static Guardrails

Architectural and style rules SHALL be enforced by fast, deterministic tooling rather than manual code review.

## 1. Rustc & Clippy Enforcement (`compiler/Cargo.toml` + `compiler/clippy.toml`)
- **[GRD-01]** `compiler/Cargo.toml` SHALL enable workspace-wide lints denying:
  - `unsafe_code` (forbid)
  - `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, `clippy::todo`, `clippy::unimplemented`, `clippy::dbg_macro`
  - `clippy::wildcard_imports`, `clippy::wildcard_enum_match_arm`
  - `clippy::allow_attributes`, `clippy::allow_attributes_without_reason`
- **[GRD-02]** `compiler/clippy.toml` SHALL ban `std::collections::HashMap`, `std::collections::HashSet`, `std::fs::*`, `std::env::*`, and `std::time::SystemTime` via `disallowed-types` and `disallowed-methods` (overridden only in driver crates and tests).
- **[GRD-03]** All Rust formatting SHALL be enforced via `compiler/rustfmt.toml` and `cargo fmt --check`.

## 2. Structural Pattern Checks (`ast-grep`)
- **[GRD-04]** `compiler/` SHALL maintain `compiler/.ast-grep/rules/*.yml` and `compiler/sgconfig.yml` scanned on every check to enforce compiler-specific invariants Clippy cannot express:
  - **IR Arena Rule:** Flag `Box<...>`, `Rc<...>`, `Arc<...>` fields inside `asterion-core` and `asterion-mir` IR definitions (`[STD-07]`).
  - **Stdio Hygiene Rule:** Flag `println!`, `eprintln!`, `print!`, `eprint!` outside `asterion-cli` and `xtask` (`[STD-13]`).
  - **Salsa Purity Rule:** Flag `Cell`, `RefCell`, `Mutex`, `RwLock`, `OnceLock` inside query definitions (`[STD-14]`).
  - **HashMap Iteration Rule:** Flag `.iter()`, `.keys()`, `.values()`, or `for ... in` on `FxHashMap`/`FxHashSet` (`[STD-10]`).
  - **Span-Free IR Rule:** Flag source span types (`TextRange`, `Span`) in `asterion-core` and `asterion-mir` IR definitions, and in diagnostics built outside `asterion-syntax` (`[PAT-01]`, `[PAT-12]`).

## 3. Repository Automation (`xtask` & `justfile`)
- **[GRD-05]** `just check` (delegating to `cargo xtask check` in `compiler/`) SHALL serve as the single deterministic entrypoint for local and CI verification, running formatting, Clippy, `ast-grep`, layer checks, and spec-sync checks.
- **[GRD-06]** WHEN `cargo xtask check` runs, it SHALL inspect `cargo metadata` and fail IF any crate violates the layer dependency rules in `[WS-02]`–`[WS-07]`.
- **[GRD-07]** WHEN `cargo xtask check` runs, it SHALL parse all `[XXX-NN]` rule IDs from `design/spec/*.md` and fail IF `asterion-spec` is out of sync or contains orphaned rule IDs. Rules marked *Withdrawn* SHALL NOT produce a `SpecRule` variant, and the check SHALL fail IF a withdrawn ID is reused or referenced.
- **[GRD-08]** `cargo xtask codegen` SHALL deterministically regenerate derived source files (e.g., `asterion-spec` rule tables, CST/AST boilerplate); CI SHALL fail IF generated files are dirty.

## 4. Dependency Hygiene
- **[GRD-09]** `cargo deny check` SHALL enforce allowed licenses, security advisories, banned crates, and duplicate dependency limits via `compiler/deny.toml`.
- **[GRD-10]** `cargo machete` (or equivalent) SHALL fail CI IF any crate declares unused dependencies.

## 5. Runtime Compiler Self-Verification & Size Budgets
- **[GRD-11]** WHILE running in debug or test builds (`#[cfg(debug_assertions)]`), every pass producing or transforming Core Asterion IR or MIR SHALL invoke `core-lint` (`[ARC-09]`) or `mir-lint` (`[ARC-19]`) and fail immediately IF the IR violates type, effect, mode, CFG, or Perceus invariants.
- **[GRD-12]** Hot IR node enums (`asterion-syntax`, `asterion-core`, `asterion-mir`) SHALL include compile-time `size_of` assertions (`[PAT-04]`) to prevent accidental memory regressions.
