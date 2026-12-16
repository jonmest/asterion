# 01 — Workspace Layout & Crate Boundaries

## 1. Repository & Crate Topology
The repository keeps each ecosystem self-contained under a top-level directory, unified by a root `justfile`:

```text
asterion/
  design/                      # design.md, spec/, formal/ (Lean 4), engineering/, plan/, examples/
  compiler/                    # Self-contained Rust workspace (Cargo.toml, toolchains, lints)
    crates/
      asterion-span            # Layer 0: FileId, TextRange, Anchor, symbols, UnorderedMap
      asterion-spec            # Layer 0: generated SpecRule constants ([MOD-05], ...)
      asterion-diag            # Layer 0: diagnostics as data (requires SpecRule)
      asterion-syntax          # Layer 1: lossless CST, lexer, error-resilient parser
      asterion-fmt             # Layer 1: formatter over the CST
      asterion-core            # Layer 2: Core IR, text format, core-lint
      asterion-project         # Layer 2: manifest, lock file, layers, package versions
      asterion-resolve         # Layer 2: ItemTree, imports, names
      asterion-check           # Layer 2: types, effects, exhaustiveness, lowering to Core
      asterion-modes           # Layer 2: mode checking on Core
      asterion-interp          # Layer 3: reference interpreter for Core
      asterion-mir             # Layer 3: structured MIR, effects, cleanup, closures, RC, mir-lint
      asterion-codegen-js      # Layer 4: ES modules, .d.ts, source maps
      asterion-codegen-cranelift # Layer 4: fast native development builds
      asterion-codegen-llvm    # Layer 4: optimized native builds, as LLVM IR text
      asterion-db              # Engine:  Salsa database, VFS inputs, queries
      asterion-render          # Driver:  shows diagnostics in a terminal or as JSON
      asterion-cli             # Driver:  the `asterion` command
      asterion-lsp             # Driver:  language server
      asterion-oracle          # Verify:  random programs, comparisons between backends and Lean
      xtask                    # Tooling: repository checks and code generation
  stdlib/                      # Asterion standard library (.ast)
  runtime/
    native/                    # Own Rust workspace: memory, fibers, I/O. `unsafe` is allowed here
    js/                        # TypeScript runtime
  editors/                     # Editor integrations & grammars
  tests/                       # Language-level conformance fixtures (.ast)
  justfile                     # Unified root task runner (`just check`, `just test`, ...)
```

## 2. Layer Dependency Rules
- **[WS-01]** All Rust crates under `compiler/crates/` SHALL inherit dependency versions and lint configuration from `compiler/Cargo.toml` (`[workspace.dependencies]` and `[workspace.lints]`).
- **[WS-02]** Layer 0 crates (`asterion-span`, `asterion-spec`, `asterion-diag`) SHALL NOT depend on any compiler pass, Salsa, or I/O framework.
- **[WS-03]** `asterion-syntax` and `asterion-fmt` SHALL depend only on Layer 0 crates, parsing primitives, and (for `asterion-fmt`) `asterion-syntax`. They SHALL NOT depend on `asterion-db`, filesystem APIs, or module resolution (enforcing `[ARC-06]`).
- **[WS-04]** `asterion-core` SHALL depend only on Layer 0 crates and arena/collection utilities; it SHALL NOT depend on `asterion-syntax` or `asterion-db`.
- **[WS-05]** Dependencies between the middle crates are limited to the following. All of them MAY also use Layer 0, and none MAY depend on `asterion-db`.

  | Crate | May depend on |
  |---|---|
  | `asterion-project` | (nothing further) |
  | `asterion-resolve` | `asterion-syntax`, `asterion-project` |
  | `asterion-check` | `asterion-resolve`, `asterion-syntax`, `asterion-core` |
  | `asterion-modes` | `asterion-core` |
  | `asterion-interp` | `asterion-core` |
  | `asterion-mir` | `asterion-core` |
- **[WS-06]** Backend crates (`asterion-codegen-*`) SHALL depend only on `asterion-mir` and Layer 0 crates; they SHALL NOT depend on `asterion-syntax`, `asterion-check`, or `asterion-db` (enforcing `[ARC-10]`).
- **[WS-07]** Driver crates (`asterion-cli`, `asterion-lsp`, `asterion-render`) SHALL remain thin orchestration shells and SHALL NOT implement compiler analysis or lowering logic. `asterion-db` defines the queries, but each query only calls a function from another crate, so every pass can be tested without Salsa.

## 3. Module Layout & Build Hygiene
- **[WS-08]** Crates SHALL favor a flat module layout (single `src/` directory with cohesive files); WHEN a crate grows deep nested module trees, the crate SHALL be evaluated for splitting.
- **[WS-09]** The Rust workspace SHALL keep all Rust toolchain and tooling configs (`Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`, `deny.toml`) scoped inside `compiler/` rather than the repository root.
- **[WS-10]** WHERE a backend needs tools that not every developer has (e.g., `clang` for `asterion-codegen-llvm`), its tests SHALL be excluded from everyday runs, and the compiler SHALL report a missing tool clearly.
- **[WS-11]** The workspace SHALL minimize procedural macro dependencies; WHERE repetitive boilerplate is needed (e.g., `SpecRule`, CST/AST accessors), it SHALL be generated deterministically via `cargo xtask codegen`.
- **[WS-12]** The repository root SHALL provide a thin `justfile` exposing unified cross-ecosystem commands (`just check`, `just test`, `just fmt`, `just formal`) that delegate into `compiler/` and `design/formal/`.

- **[WS-13]** The allowed dependencies of every crate SHALL be listed in `compiler/layers.toml`, which `[GRD-06]` checks. Adding a crate or an edge is a change to the architecture and needs a decision record (`[WFL-04]`).
