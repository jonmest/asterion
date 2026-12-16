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
- **Algebraic effects and handlers:** One-shot, typed algebraic effects unify I/O, failure, state, and structured concurrency (`Async`) without `async`/`await` function coloring. Tasks run in parallel on native targets, and data races are compile-time errors.
- **Capability-based I/O:** No global singletons for clock, network, filesystem, or randomness. Side effects are declared in signatures (`/ {Http, Clock}`) and supplied via handlers. The runtime supplies the real ones to `main`, whose signature lists everything the program can do to the outside world.
- **Dependable cleanup:** `defer` runs cleanup however a block ends, including failure and cancellation, so libraries can offer safe scoped helpers such as `Db.transaction`.
- **Compiler-enforced purity:** Pure functions omit the effect clause and cannot perform I/O, making the boundary between functional core (`decide`/`evolve`/`update`) and imperative shell a type-checked invariant.

### 3.3 Immutability by Default, Control on Demand
- **Immutable by default:** Bindings and data structures are immutable unless explicitly scoped (`let mut` locally).
- **Opt-in modes:** Everyday code uses default memory management with zero annotations. Performance-critical paths opt into `local` (stack-bound, non-escaping) and `unique` (sole-owner, safe in-place mutation) modes.
- **Explicit unboxed layouts:** Opt-in unboxed value types for cache-friendly flat arrays and structs on native targets.

### 3.4 Structural & Architectural Guardrails
- **Acyclic module graphs and layers:** Circular module imports are a compile-time error, and a package can declare layers, such as a domain that may not import adapters, which the compiler enforces.
- **Dependencies you can judge:** Installing or building a package never runs its code, and a program must name every dependency that calls foreign code.
- **Strict FFI boundaries (`extern`):** Foreign calls (C on native, JS/DOM on frontend) must declare their effects and wrap nullable/throwing boundaries into `Option`/`Result`.
- **Safe tagged templates:** Desugared template literals (such as `sql"..."`) pass static fragments and interpolated values separately to prevent injection bugs by construction.
- **First-class testing:** Built-in unit tests (inline or separate files) and property-based testing (`forall`), with local effect handlers for deterministic I/O testing without mocking frameworks.

### 3.5 Full-Stack Cohesion
- **Shared domain layer:** Domain types, state machines, validation logic, and wire codecs (`deriving (Codec)`) compile identically to both native backend and JS frontend targets.
- **Typed remote calls:** An effect marked `deriving (Remote)` describes an API. The compiler generates client and server code with validation, request IDs, access checks, and logging, and a tool rejects changes that break older clients or stored data.
- **One JSON format:** The encoding is part of the language and identical on every target.
- **Frontend as a library:** The Elm Architecture needs no special syntax: `update` and `view` are pure functions, and commands are data.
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
- **Default arguments and function overloading.**
- **JSX in v1** (it can be added later without breaking code).
- **Catching panics:** a panic means a bug and ends the program.
- **Multi-shot continuations** (handlers are restricted to one-shot continuations to keep runtime semantics and FFI predictable).

## 5. Compiler & Verification Architecture
- **Host & Frontend:** Written in Rust using a **query-based incremental architecture** (Salsa-style) with arena-allocated, error-resilient IRs. A small interpreter for the shared core language defines the expected behavior of every backend. The compiler and LSP share one engine, supporting sub-second incremental checks and first-class typed holes (`?hole`).
- **Backends:**
  - *Native:* Cranelift (fast dev/JIT) + LLVM (optimizing release), backed by Perceus-style reference counting (in-place reuse for `unique` values) and evidence-passing effect compilation.
  - *Frontend:* Clean JavaScript emit for small bundles and direct DOM/ecosystem interop.
- **Formal Verification:** A stripped-down **Core Asterion** calculus is formalized in Lean 4 to prove type, effect, and mode soundness. The model covers a subset of the language, listed in `formal/README.md`, and grows with it.
- **Spec Traceability:** All normative specification rules in `spec/` carry stable IDs (e.g., `[MOD-01]`, `[EFF-03]`) referenced directly by compiler diagnostics and conformance tests.

## 6. How the Specification Keeps These Promises
Every promise above has to be backed by rules. If a change to the specification weakens a row in this table, it is a design change and needs a decision record (`engineering/06-workflow.md`).

| Promise | Kept by |
|---|---|
| Illegal states cannot be represented | Sum types with exhaustive matching `[EXP-15]`, opaque types `[MOD-13]`–`[MOD-18]`, validated decoding `[MOD-21]` |
| Side effects are explicit | `[EFF-03]`, `[EFF-06]`, `[PRG-03]`, `[MOD-20]`; foreign code is marked `IO` `[PRG-08]` |
| You pay for control only where you ask for it | Modes are optional `[MODE-02]`, `[MODE-38]`; the compiler warns about costly copies |
| Failures are never lost | No ignored results `[EXP-45]`, `Fail` in signatures `[EFF-44]`, `[EFF-40]`, remote failures visible `[RMT-02]` |
| Cleanup always runs | `[EXP-33]`, `[EFF-28]`, `[EFF-35]`; the exception is `panic` `[MODE-26]` |
| No data races | `[EFF-31]`, `[EFF-33]`, `[MODE-27]` |
| No undefined behavior | Overflow `[TYP-43]`, indexing `[EXP-42]`, stack and memory `[EXP-48]`; foreign code is the limit of this promise |
| Same result on every target | Numbers `[TYP-43]`–`[TYP-48]`, text `[TYP-49]`, map order `[TYP-30]`, JSON `[TYP-26]`; differences are listed in `[TYP-47]`, `[EFF-32]`, `[EXP-31]` |
| Architecture is enforced | Acyclic imports `[MOD-04]`, layers `[PKG-09]`, purity `[EFF-06]` |
| Old data and old clients keep working | `[TYP-39]`, `[RMT-12]`, `[RMT-13]` |
| Safe supply chain | `[PKG-08]`, `[PKG-10]`–`[PKG-12]` |
