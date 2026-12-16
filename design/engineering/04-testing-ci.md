# 04 — Testing Strategy & Fast CI Pipelines

## 1. Compiler Testing Pyramid
- **[TST-01]** Tests SHALL target the lowest IR layer capable of observing the behavior under test:
  - Lexer/parser/formatter → `asterion-syntax` CST snapshots.
  - Resolution/type/effect/mode checks → in-process `asterion-check` / `asterion-db` tests.
  - Lowering/Perceus/effect passes → `asterion-core` (`core-lint`) and `asterion-mir` snapshots.
  - Codegen → targeted MIR-to-JS and MIR-to-Cranelift/LLVM tests.
- **[TST-02]** End-to-end CLI subprocess tests SHALL be limited to a small smoke suite covering CLI flags, exit codes, and multi-file builds; diagnostic and semantic tests SHALL run in-process.

## 2. Single-Binary & Data-Driven Harnesses
- **[TST-03]** Each crate SHALL consolidate integration tests into a single integration test binary (`tests/it/main.rs`) rather than creating many top-level `tests/*.rs` executables (avoiding per-file link overhead).
- **[TST-04]** Language conformance tests SHALL be stored as `.ast` files under `tests/conformance/`, in one folder per chapter, and named by rule ID (e.g., `modules/MOD_05_import_cycle.ast`). One in-process harness runs them all. Each rule SHOULD have at least one program that is accepted and one that is rejected. The expectation is written in the file:
  ```text
  //! run            (or: check, fail)
  //! stdout: 3

  let send = || consume(buffer)
  send()
  send()   //~ error[MODE-21]: already used
  ```
  A test fails if an expected error is missing, is on another line, or names another rule, and also if there are errors that were not expected.
- **[TST-05]** CST, diagnostics, Core IR, MIR, and JS output SHALL use snapshot tests with `insta`. Snapshots are small and show one thing. A change that updates many snapshots SHALL explain in its description why they changed; accepting them without reading is the main way snapshot tests lose their value.

## 3. Property-Based & Differential Verification
- **[TST-06]** **Parser properties:** for any UTF-8 input, parsing never panics (`[ARC-02]`) and the tree prints back to exactly the input (`[ARC-05]`). For any valid program, formatting does not change its tokens other than whitespace and separators, and formatting twice equals formatting once (`[ARC-24]`).
- **[TST-07]** **Comparing backends:** `asterion-oracle` SHALL generate random well-typed programs and run each in the interpreter, on JS, and on native. Output, exit code, and the order of effects SHALL be the same (`[ARC-18]`).
  - Programs are generated from types downward, so that they are valid by construction, and include effects, handlers, `defer`, and modes.
  - A failing program is reduced automatically, and the small version is added to the conformance tests.
- **[TST-15]** **Checker soundness:** Programs that `asterion-check` and `asterion-modes` accept SHALL never hit the interpreter's safety checks. In test mode, the interpreter detects use of a `local` value after its block ended, a second use of a `once` value, two owners of a `unique` value, and a `defer` that did not run exactly once. This tests the mode rules that the Lean model does not cover yet.
- **[TST-16]** **IR text formats:** For every Core and MIR module in the test suite, printing and parsing it again gives the same module (`[PAT-07]`).
- **[TST-17]** **Incremental builds:** After a random series of edits, checking incrementally SHALL give exactly the same result as checking from scratch. Separate tests assert which queries run again: adding a comment reruns only parsing, and editing a function body never rechecks its callers.

## 4. Three-Tier CI Pipeline
- **[TST-08]** **Tier 0 (local, before each commit, target `< 3s`):** `just quick`: formatting, ast-grep with its rule tests, spelling, and `xtask` checks for layers, specs, and budgets, without compiling the workspace.
- **[TST-09]** **Tier 1 (every change, target `< 5m`):** `just check`: Tier 0, Clippy, dependency rules, and all tests of the default crates, with a small fixed number of random cases from a fixed seed.
- **[TST-10]** **Tier 2 (before merging, where paths require it, and nightly):** LLVM tests, Lean proofs, Miri on the native runtime, security advisories, long random and fuzz runs with a new seed, coverage, mutation tests, and benchmarks. A nightly failure opens an issue with the seed and the reduced program.
- **[TST-11]** WHEN a PR modifies only `design/formal/` or `compiler/crates/asterion-codegen-llvm/`, CI path filters SHALL run only the relevant verification jobs rather than rebuilding unrelated targets.

## 5. Build & Execution Speed Budgets
- **[TST-12]** Test execution SHALL use `cargo-nextest` with a configured `slow-timeout` in `compiler/.config/nextest.toml` so regressions in individual test latency are flagged immediately.
- **[TST-13]** `compiler/Cargo.toml` SHALL set `[profile.dev.package."*"] opt-level = 2` so dependencies (Salsa, Cranelift, snapshot/proptest libs) execute fast while workspace crates retain fast incremental debug compiles.
- **[TST-14]** Linking SHALL be fast without setup. On x86-64 Linux, Rust already uses `lld` by default, so no linker is configured. CI SHALL cache the installed tools and Cargo build artifacts.

## 6. Quality of Tests
- **[TST-18]** A bug fix SHALL come with a test that fails without the fix.
- **[TST-19]** A test that sometimes fails is a bug. It is fixed or removed within a week, never retried automatically.
- **[TST-20]** `cargo mutants` runs nightly on the checking crates (`asterion-resolve`, `asterion-check`, `asterion-modes`) and the lints. A surviving mutant means that a rule could be broken without anyone noticing. The count is a ratchet (`[GRD-15]`).
- **[TST-21]** The programs in `design/examples/` SHALL be part of the test suite from the milestone that supports them.

## 7. Performance
- **[TST-22]** Benchmarks SHALL measure: lines checked per second, time to recheck after one edit, memory per line, size of the JS output, and the running time of sample programs. They compare with the previous release. A change that makes one more than 5% worse needs a reason in its description.
- **[TST-23]** Targets for a project of 100,000 lines on a current laptop: under 100 ms from an edit to updated errors in the editor, and under 5 s for a full check.
