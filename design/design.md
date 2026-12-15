# Asterion — Design Document

## 1. Mission
Asterion is a strict, statically typed ML-family language for building full-stack production systems (native backend, JavaScript frontend). It makes clean, modular architecture—Sans-IO, The Elm Architecture (TEA), Hexagonal (Ports & Adapters), Event Sourcing/CQRS, and typed actor-style concurrency—the path of least resistance and enforces core architectural boundaries at compile time.

## 2. North Star
**"Make illegal states unrepresentable, keep side effects explicit, and pay for low-level control only where you ask for it."**

Asterion aims for the middle ground between systems languages and high-level application languages: strong static guarantees and predictable performance without forcing manual memory management or heavy ceremony on everyday domain logic.

## 3. Core Design Pillars

### 3.1 Sound, Expressive Type System
- **Strict ML core:** Algebraic data types (ADTs), records, tuples, and exhaustive pattern matching (with guards and or-patterns).
- **Bidirectional Hindley-Milner inference:** Noise-free local inference with explicit top-level signatures for fast separate compilation and clear error boundaries.
- **Zero-ceremony opaque types:** Nominal abstraction over underlying representations with zero runtime boxing and selective trait forwarding (`deriving`), enforcing "parse, don't validate" at system boundaries.
- **Coherent traits & built-in deriving:** Clean ad-hoc polymorphism (`Eq`, `Ord`, `Hash`, `Debug`, `Codec`) without type-specific operator clutter (`+.`, `List.map`) or a v1 macro system.
- **No `null`, no untyped exceptions:** Missing values use `Option[T]`; recoverable failures use `Result[T, E]` or a tracked `Fail[E]` effect. Unrecoverable programmer bugs use `panic`.

### 3.2 Tracked Effects & No Ambient Authority
- **Algebraic effects and handlers:** One-shot, typed algebraic effects unify I/O, failure, state, and structured concurrency (`Async`) without `async`/`await` function coloring.
- **Capability-based I/O:** No global singletons for clock, network, filesystem, or randomness. Side effects are declared in signatures (`/ {Http, Clock}`) and supplied via handlers.
- **Dependable cleanup:** `defer` runs cleanup however a block ends, including failure and cancellation, so libraries can offer safe scoped helpers such as `Db.transaction`.
- **Compiler-enforced purity:** Pure functions omit the effect clause and cannot perform I/O, making the boundary between functional core (`decide`/`evolve`/`update`) and imperative shell a type-checked invariant.

### 3.3 Immutability by Default, Control on Demand
- **Immutable by default:** Bindings and data structures are immutable unless explicitly scoped (`let mut` locally).
- **Opt-in modes:** Everyday code uses default memory management with zero annotations. Performance-critical paths opt into `local` (stack-bound, non-escaping) and `unique` (sole-owner, safe in-place mutation) modes.
- **Explicit unboxed layouts:** Opt-in unboxed value types for cache-friendly flat arrays and structs on native targets.

### 3.4 Structural & Architectural Guardrails
- **Acyclic module graphs:** Circular module imports are a compile-time error, enforcing a clean layered DAG across the codebase.
- **Strict FFI boundaries (`extern`):** Foreign calls (C on native, JS/DOM on frontend) must declare their effects and wrap nullable/throwing boundaries into `Option`/`Result`.
- **Safe tagged templates:** Desugared template literals (`sql"..."`, `html"..."`) pass static fragments and interpolated values separately to prevent injection bugs by construction.
- **First-class testing:** Built-in unit tests (inline or separate files) and property-based testing (`forall`), with local effect handlers for deterministic I/O testing without mocking frameworks.

### 3.5 Full-Stack Cohesion
- **Shared domain layer:** Domain types, state machines, validation logic, and wire codecs (`deriving (Codec)`) compile identically to both native backend and JS frontend targets.
- **Ergonomic surface:** Brace-delimited expression blocks, pipelines (`|>`), labeled arguments, and record update syntax (`{ state with field: val }`).

## 4. Explicit Non-Goals
Asterion will **not** include:
- **`null` or untyped exceptions.**
- **Cyclic module dependencies.**
- **OOP classes or implementation inheritance.**
- **`async`/`await` function coloring.**
- **Implicit type conversions or coercions.**
- **A general-purpose procedural macro system in v1** (replaced by built-in `deriving`, traits, and algebraic effects).
- **Mandatory borrow-checker annotations** on everyday application code.
- **Multi-shot continuations** (handlers are restricted to one-shot continuations to keep runtime semantics and FFI predictable).

## 5. Compiler & Verification Architecture
- **Host & Frontend:** Written in Rust using a **query-based incremental architecture** (Salsa-style) with arena-allocated, error-resilient IRs. The compiler and LSP share one engine, supporting sub-second incremental checks and first-class typed holes (`?hole`).
- **Backends:**
  - *Native:* Cranelift (fast dev/JIT) + LLVM (optimizing release), backed by Perceus-style reference counting (in-place reuse for `unique` values) and evidence-passing effect compilation.
  - *Frontend:* Clean JavaScript emit for small bundles and direct DOM/ecosystem interop.
- **Formal Verification:** A stripped-down **Core Asterion** calculus is formalized in Lean 4 to prove type, effect, and mode soundness. The executable Lean model serves as a reference oracle for differential property-based testing against the Rust compiler.
- **Spec Traceability:** All normative specification rules in `spec/` carry stable IDs (e.g., `[MOD-01]`, `[EFF-03]`) referenced directly by compiler diagnostics and conformance tests.
