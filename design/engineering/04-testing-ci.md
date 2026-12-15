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
- **[TST-04]** Language conformance tests SHALL be stored as `.ast` fixtures under `tests/conformance/` named by normative spec ID (e.g., `MOD_05_import_cycle.ast`) and executed in-process by a single data-driven test harness.
- **[TST-05]** CST, diagnostics, Core IR, MIR, and JS codegen outputs SHALL use deterministic snapshot testing (`expect-test` or `insta`).

## 3. Property-Based & Differential Verification
- **[TST-06]** `asterion-syntax` SHALL include property tests verifying that for arbitrary UTF-8 input, parsing never panics (`[ARC-02]`) and `parse(src).syntax().to_string() == src` (`[ARC-05]`).
- **[TST-07]** `asterion-oracle` SHALL run property-based differential tests comparing `asterion-core` against the Lean 4 reference evaluator/checker in `design/formal/` (`[ARC-18]`).

## 4. Three-Tier CI Pipeline
- **[TST-08]** **Tier 0 (Instant Local / Pre-commit, target `< 3s`):** Runs `cargo fmt --check`, `ast-grep scan`, and `xtask` metadata/spec-sync checks without compiling the workspace.
- **[TST-09]** **Tier 1 (PR Gate, target `< 3m`):** Runs `cargo clippy`, `cargo nextest` across default workspace members (frontend, Core + `core-lint`, MIR, JS, Cranelift), and bounded fixed-seed `proptest` suites (e.g., 32–64 cases per property).
- **[TST-10]** **Tier 2 (Path-Filtered / Merge Queue / Nightly):** Runs `asterion-codegen-llvm` tests, Lean 4 proof checks and high-volume differential fuzzing (`asterion-oracle`), `cargo deny`, and release benchmarks.
- **[TST-11]** WHEN a PR modifies only `design/formal/` or `compiler/crates/asterion-codegen-llvm/`, CI path filters SHALL run only the relevant verification jobs rather than rebuilding unrelated targets.

## 5. Build & Execution Speed Budgets
- **[TST-12]** Test execution SHALL use `cargo-nextest` with a configured `slow-timeout` in `compiler/.config/nextest.toml` so regressions in individual test latency are flagged immediately.
- **[TST-13]** `compiler/Cargo.toml` SHALL set `[profile.dev.package."*"] opt-level = 2` so dependencies (Salsa, Cranelift, snapshot/proptest libs) execute fast while workspace crates retain fast incremental debug compiles.
- **[TST-14]** `compiler/.cargo/config.toml` SHALL configure a fast linker (`mold` on Linux, `lld` on macOS/Windows) where available, and CI SHALL cache Cargo build artifacts across runs.
