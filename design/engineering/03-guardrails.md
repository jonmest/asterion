# 03 — Deterministic Checks & Static Guardrails

Architectural and style rules SHALL be enforced by fast, deterministic tooling rather than manual code review.

## 1. Rustc & Clippy Enforcement (`compiler/Cargo.toml` + `compiler/clippy.toml`)
- **[GRD-01]** `compiler/Cargo.toml` SHALL deny, for the whole workspace, `clippy::all`, `clippy::pedantic`, and the selected stricter lints listed there. Each of those names the standard it enforces. No crate MAY opt out of the workspace lints.
- **[GRD-02]** `compiler/clippy.toml` SHALL ban unordered maps, clocks, file access, environment access, and starting threads via `disallowed-types` and `disallowed-methods`. Clippy needs each item listed by name, so the ast-grep rule `no-direct-io` covers whole modules such as `std::fs`.
- **[GRD-03]** All Rust formatting SHALL be enforced via `compiler/rustfmt.toml` and `cargo fmt --check`.

## 2. Structural Pattern Checks (`ast-grep`)
- **[GRD-04]** `compiler/` SHALL maintain `compiler/.ast-grep/rules/*.yml` and `compiler/sgconfig.yml`, scanned on every check, for rules Clippy cannot express:

  | Rule | Enforces |
  |---|---|
  | `ir-no-owned-pointers` | No `Box`, `Rc`, or `Arc` inside Core and MIR types (`[STD-07]`) |
  | `ir-no-spans` | No source positions in Core and MIR (`[PAT-01]`) |
  | `no-hidden-state` | No `RefCell`, locks, atomics, statics, or thread-locals in passes (`[STD-14]`) |
  | `no-direct-io` | No files, environment, network, or processes outside drivers (`[STD-12]`) |
  | `no-string-errors` | No `Result<_, String>` (`[STD-17]`) |
  | `no-raw-ids` | No plain numbers in fields named like an ID (`[STD-16]`) |
  | `no-debug-text-for-users` | No `{:?}` in diagnostics (`[STD-20]`) |
  | `todo-needs-issue`, `ignored-test-needs-issue` | `[GRD-16]` |
- **[GRD-13]** Every ast-grep rule SHALL have examples of good and bad code in `compiler/.ast-grep/tests/`, checked by `just quick`. A rule without a test may silently match nothing.

## 3. Repository Automation (`xtask` & `justfile`)
- **[GRD-05]** `just check` SHALL be the single entry point for local and CI verification. It runs the fast checks first: formatting, ast-grep, spelling, spec and layer checks (`just quick`, no compilation), then Clippy and dependency checks, then tests. CI SHALL run the same commands, so that passing locally means passing in CI.
- **[GRD-06]** WHEN `cargo xtask check` runs, it SHALL inspect `cargo metadata` and fail IF any crate violates the layer dependency rules in `[WS-02]`–`[WS-07]`, as listed in `compiler/layers.toml` (`[WS-13]`).
- **[GRD-07]** WHEN `cargo xtask check` runs, it SHALL parse all `[XXX-NN]` rule IDs from `design/spec/*.md` and fail IF `asterion-spec` is out of sync or contains orphaned rule IDs. Rules marked *Withdrawn* SHALL NOT produce a `SpecRule` constant, and `spec_check` (`[GRD-19]`) fails IF a withdrawn ID is reused or referenced.
- **[GRD-08]** `cargo xtask codegen` SHALL deterministically regenerate derived source files (e.g., `asterion-spec` rule tables, CST/AST boilerplate); CI SHALL fail IF generated files are dirty.

## 4. Dependency Hygiene
- **[GRD-09]** `cargo deny check` SHALL enforce allowed licenses, security advisories, banned crates, and duplicate dependency limits via `compiler/deny.toml`.
- **[GRD-10]** `cargo machete` (or equivalent) SHALL fail CI IF any crate declares unused dependencies.

## 5. Runtime Compiler Self-Verification & Size Budgets
- **[GRD-11]** In debug and test builds, and in fuzzing builds of any kind, every pass that produces or changes Core or MIR SHALL run `core-lint` (`[ARC-09]`) or `mir-lint` (`[ARC-19]`) on its result. A violation is an internal compiler error that names the pass. `--verify-ir` turns the same checks on in release builds.
- **[GRD-12]** Hot IR node enums (`asterion-syntax`, `asterion-core`, `asterion-mir`) SHALL include compile-time `size_of` assertions (`[PAT-04]`) to prevent accidental memory regressions.

## 6. Keeping Quality Over Time
Rules stop new problems. These checks stop slow decline.
- **[GRD-14]** **Budgets:** The limits of `[STD-21]` are set in `compiler/clippy.toml`, and `cargo xtask check` counts lines per file. Raising a limit is a change to the standards (`[WFL-04]`), not a way to get one change merged.
- **[GRD-15]** **Ratchets:** `compiler/ratchet.toml` stores numbers that may only improve. A change that makes one worse fails; a change that improves one updates the file with `cargo xtask ratchet`.

  | Number | Direction |
  |---|---|
  | `#[expect(...)]` suppressions, per lint | down |
  | Spec rules without a test (`[GRD-17]`) | down |
  | Line coverage per crate | up |
  | Mutants that no test catches, per crate | down |
  | Third-party dependencies | down, unless a decision record allows one |
- **[GRD-16]** A `TODO` SHALL name an issue, as in `TODO(#123)`, and so SHALL an ignored test. `cargo xtask check` fails when the issue number is missing; a weekly job lists those whose issue is closed.
- **[GRD-17]** **Every rule is tested:** `cargo xtask spec-coverage` SHALL match each rule in `design/spec/` with its tests and report those without any. A conformance test names its rule in the file name (`[TST-04]`); a Rust test does so in a comment directly above `#[test]`, as in `// [ARC-22]`. A rule that cannot be tested, such as a naming convention for documents, is listed in `design/spec/untestable.toml` with a reason.
- **[GRD-18]** **Exceptions are visible:** `cargo xtask exceptions` SHALL list every suppressed lint with its reason. The list is read during each health review (`[WFL-12]`).
- **[GRD-19]** The design documents are checked like code: `design/tools/spec_check` verifies that all rule IDs exist, are defined once, and are not withdrawn. `cargo xtask check` parses all Asterion code in the documents, and `asterion fmt --check` verifies the programs in `design/examples/`.
- **[GRD-20]** **Standard library:** The same ideas apply to code written in Asterion. `stdlib/` SHALL pass `asterion fmt --check` and `asterion check --deny-warnings`, every `pub` function has a doc comment and a test, and only modules in its `foreign` layer contain `extern`.
