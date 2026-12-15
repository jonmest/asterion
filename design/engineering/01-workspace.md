# 01 — Workspace Layout & Crate Boundaries

## 1. Repository & Crate Topology
The repository keeps each ecosystem self-contained under a top-level directory, unified by a root `justfile`:

```text
asterion/
  design/                      # design.md, spec/, formal/ (Lean 4), engineering/
  compiler/                    # Self-contained Rust workspace (Cargo.toml, toolchains, lints)
    crates/
      asterion-span            # Layer 0: FileId, TextRange, Anchor, interned symbols
      asterion-spec            # Layer 0: Generated SpecRule enum ([MOD-05], ...)
      asterion-diag            # Layer 0: Diagnostics & renderer (requires SpecRule)
      asterion-syntax          # Layer 1: Lossless CST, lexer, error-resilient parser
      asterion-core            # Layer 2: Core Asterion IR, pretty-printer, core-lint
      asterion-check           # Layer 2: Name resolution, desugaring, type/effect/mode check
      asterion-db              # Engine:  Salsa database, VFS inputs, module DAG check
      asterion-mir             # Layer 3: ANF/CFG, effect lowering, closures, Perceus RC
      asterion-codegen-cranelift # Layer 4: Fast dev/JIT native backend
      asterion-codegen-llvm    # Layer 4: Optimizing release native backend
      asterion-codegen-js      # Layer 4: ES modules, .d.ts, source maps
      asterion-cli             # Driver:  CLI shell over asterion-db + backends
      asterion-lsp             # Driver:  LSP server over asterion-db + asterion-syntax
      asterion-fmt             # Driver:  Formatter over asterion-syntax CST
      asterion-oracle          # Verify:  Differential harness for design/formal (Lean 4)
      xtask                    # Tooling: Repo checks, layer validation, codegen
  stdlib/                      # Asterion standard library (.ast)
  runtime/                     # Native (Perceus/fibers) & JS runtime shims
  editors/                     # Editor integrations & grammars
  tests/                       # Language-level conformance fixtures (.ast)
  justfile                     # Unified root task runner (`just check`, `just test`, ...)
```

## 2. Layer Dependency Rules
- **[WS-01]** All Rust crates under `compiler/crates/` SHALL inherit dependency versions and lint configuration from `compiler/Cargo.toml` (`[workspace.dependencies]` and `[workspace.lints]`).
- **[WS-02]** Layer 0 crates (`asterion-span`, `asterion-spec`, `asterion-diag`) SHALL NOT depend on any compiler pass, Salsa, or I/O framework.
- **[WS-03]** `asterion-syntax` SHALL depend only on Layer 0 crates and parsing primitives; it SHALL NOT depend on `asterion-db`, filesystem APIs, or module resolution (enforcing `[ARC-06]`).
- **[WS-04]** `asterion-core` SHALL depend only on Layer 0 crates and arena/collection utilities; it SHALL NOT depend on `asterion-syntax` or `asterion-db`.
- **[WS-05]** `asterion-mir` SHALL depend on `asterion-core` and Layer 0 crates; it SHALL NOT depend on `asterion-syntax`, `asterion-check`, or `asterion-db`.
- **[WS-06]** Backend crates (`asterion-codegen-*`) SHALL depend only on `asterion-mir` and Layer 0 crates; they SHALL NOT depend on `asterion-syntax`, `asterion-check`, or `asterion-db` (enforcing `[ARC-10]`).
- **[WS-07]** Driver crates (`asterion-cli`, `asterion-lsp`, `asterion-fmt`) SHALL remain thin orchestration shells and SHALL NOT implement compiler analysis or lowering logic.

## 3. Module Layout & Build Hygiene
- **[WS-08]** Crates SHALL favor a flat module layout (single `src/` directory with cohesive files); WHEN a crate grows deep nested module trees, the crate SHALL be evaluated for splitting.
- **[WS-09]** The Rust workspace SHALL keep all Rust toolchain and tooling configs (`Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`, `deny.toml`) scoped inside `compiler/` rather than the repository root.
- **[WS-10]** WHERE an optional heavyweight backend exists (e.g., `asterion-codegen-llvm`), it SHALL be excluded from `compiler/Cargo.toml` `[workspace] default-members` so everyday builds and frontend tests do not compile or link it.
- **[WS-11]** The workspace SHALL minimize procedural macro dependencies; WHERE repetitive boilerplate is needed (e.g., `SpecRule`, CST/AST accessors), it SHALL be generated deterministically via `cargo xtask codegen`.
- **[WS-12]** The repository root SHALL provide a thin `justfile` exposing unified cross-ecosystem commands (`just check`, `just test`, `just fmt`, `just formal`) that delegate into `compiler/` and `design/formal/`.
