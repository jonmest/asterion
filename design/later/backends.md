# Turning Programs into JavaScript and Machine Code

**What:** Details of how checked programs become JavaScript and machine code.

**Why later:** None of it is built yet. JavaScript comes first (`decisions/0010-javascript-first.md`), and it needs Core, which `[ARC-07]` to `[ARC-10]` describe.

**Come back when:** We build Core, JavaScript, or machine code.

## Rules
- **[ARC-01]** The compiler is implemented in Rust as a **query-based incremental engine** (Salsa-style) shared directly by the CLI compiler (`asterion`) and the Language Server (`asterion-lsp`), separating top-level item signatures (`ItemTree`) from function bodies so body edits do not invalidate callers.
- **[ARC-03]** Syntax and IR nodes SHALL be arena-allocated (indexed IDs, `[PAT-03]`) to minimize pointer chasing. Core IR, MIR, and stored diagnostics SHALL NOT contain source positions, so whitespace and comment edits neither trigger rechecking nor leave diagnostics pointing at stale locations (`[PAT-01]`, `[PAT-12]`).
- **[ARC-07]** Surface sugar (`if`/`else`, `for`/`while`, pipelines `|>`, labeled arguments, method calls, record updates, tagged templates, `deriving`) is completely desugared before or during lowering to Core. Trait calls become calls through explicit implementation arguments.
- **[ARC-08]** Core is an explicitly typed, effect-annotated, and mode-annotated lambda calculus. It contains:
  - functions with explicit type, row, and trait-implementation parameters, and recursion between top-level functions;
  - records, sum types, pattern matching, and variables that can be assigned;
  - `loop` with `break` and `continue`, so that loops need no recursion;
  - `perform`, `handle`, `resume`, and `defer`.
- **[ARC-09]** **Core Lint Invariant:** Core SHALL have a standalone, fast type/effect/mode verifier (`core-lint`) that can be run after every Core optimization pass (inlining, specialization, dead-code elimination) to catch compiler bugs immediately.
- **[ARC-10]** Core Asterion is the **single shared semantic boundary**: all backends start from it. The Lean model covers a subset of Core, which `design/formal/README.md` SHALL list exactly.
- **[ARC-11]** MIR gives every intermediate result a name and makes evaluation order explicit. It stays structured: it has `if`, `switch`, `loop`, and labeled blocks, but no free jumps.
  - The JS backend can then emit ordinary JS control flow, and inserting reference counts works on a tree.
  - Native backends turn this structure into basic blocks themselves.
- **[ARC-12]** Lowers algebraic effects:
  - Tail-resumptive handlers lower to direct evidence-passing calls (`[EFF-15]`).
  - Handlers are matched to operations by the types in Core (`[EFF-30]`), never by looking up an effect's name at runtime. The handlers for a row variable are passed separately from those for named effects.
  - Suspending / `Async` handlers lower to fiber/stack-switching primitives (Native) or to generators driven by the JS runtime (JS).
- **[ARC-13]** Performs closure conversion (capturing environment structs, respecting `local` stack allocation where applicable); top-level `fn` definitions lower to static code pointers so closures cannot form strong reference cycles (`[MODE-30]`).
- **[ARC-14]** On the Native path, compiles generic functions, types, and trait calls as `[TYP-31]` says; on the JS path, generic functions are shared and take trait implementations as arguments. On the Native path, also inserts Perceus reference-counting operations (`dup`, `drop`, and in-place `reuse` for `unique` values per `[MODE-10]`) with no cycle collector required (`[MODE-29]`–`[MODE-31]`), and lowers `unboxed` structs to flat memory layouts.
- **[ARC-15]** **Native Backend:** Uses Cranelift for fast development builds and tests, and LLVM for optimized release builds, with constant-space self and general/mutual tail calls (`[EXP-30]`–`[EXP-31]`). Cranelift writes object files. The LLVM backend writes LLVM IR as text and runs a pinned version of `clang`, so the compiler itself does not link LLVM. The system linker combines the results with the runtime library.
- **[ARC-16]** **JS Backend:** Emits clean ES modules (`.js`), TypeScript declarations (`.d.ts`) per `[FFI-10]`–`[FFI-11]`, and source maps (`.js.map`), erasing modes after static verification per `[MODE-28]`. Self-recursive tail calls SHALL lower directly to `while (true)` loops without trampolines (`[EXP-30]`); general/mutual tail-call optimization is not guaranteed in v1 (`[EXP-31]`).
- **[ARC-17]** **Formal Model:** Core Asterion (`[ARC-08]`) SHALL be formalized in Lean 4 with machine-checked proofs of Progress, Preservation, effect safety, and mode safety (`local` non-escape, `unique` non-aliasing, `once` values used at most once). The proof of `unique` non-aliasing is still outstanding.
- **[ARC-19]** **MIR Lint Invariant:** MIR SHALL have a standalone verifier (`mir-lint`) that runs after every MIR lowering or optimization pass. It SHALL check only the invariants that hold at that stage:
  - Always: every name is defined before use and only once, labels exist, types agree, `local` non-escape, and a single owner for every `once` value.
  - After cleanup lowering: pending `defer` expressions run exactly once on every path that leaves their block, including stopped and cancelled computations (`[EXP-33]`, `[EFF-28]`).
  - After reference-count insertion (native only): Perceus `dup`/`drop` balance.
- **[ARC-23]** **Commands:** The `asterion` program offers `new`, `check`, `build`, `run`, `test`, `fmt`, `doc`, `explain`, `debug`, `replay`, `update`, `publish`, `audit`, `schema`, and `lsp`.
- **[ARC-25]** **Reproducible builds:** The same source, lock file, and compiler version SHALL give byte-for-byte the same output.
- **[ARC-26]** **Stopping and cleanup:** When a computation is stopped (`[EFF-13]`), the operation it was waiting in returns a stop signal instead of a value. Compiled code checks for this signal after every call that can be stopped, runs its pending `defer` expressions, and passes the signal on. The native backend does not rely on C++ exceptions for it. The JS backend uses `throw` instead of the signal. Only the handler that stops the computation catches what is thrown, and a panic is never caught (`../decisions/0013-failures-in-javascript.md`).
- **[ARC-27]** **Mode checking on Core:** Modes are checked on Core rather than on source code, because Core has fewer constructs and explicit types. Every Core node can be traced back to its source (`[PAT-01]`), so messages still point to what the user wrote. The same checker runs after Core passes as the mode part of `core-lint` (`[ARC-09]`).
- **[ARC-29]** **Exported signatures:** MIR is mostly untyped towards the outside, but `.d.ts` files need types. MIR modules therefore carry the source-level signatures of exported declarations, so that the JS backend does not depend on Core.
- **[TYP-05]** On the JS target, `i64` and `u64` SHALL keep exact 64-bit semantics by using `BigInt`, and `f32` results SHALL be rounded to 32 bits.
- **[TYP-08]** `unboxed type Name = { ... }` instructs the native backend to store the record flat inline (no heap boxing); `unboxed` is ignored or erased on the JS target without changing semantics. Only record types can be `unboxed`, and an unboxed record SHALL NOT contain itself.
- **[TYP-12]** On the JS target, sum types SHALL compile to tagged discriminated unions (e.g., `{ tag: "Variant", ... }`) with matching `.d.ts` definitions for TypeScript interop.
- **[TYP-31]** **Compiling generics:** Both targets SHALL give the same results, so this affects only speed and size.
  - On native targets, a generic function SHALL have a shared version that receives a description of its types: their size, and how to copy and free their values. Where the types are known, the compiler SHOULD make a copy for them, which needs no description (`../decisions/0012-types-of-variants.md`).
  - On JS, each generic function SHOULD be emitted once and shared by all types, to keep downloads small. The trait implementations it needs are passed as extra arguments. The compiler MAY make separate copies where that helps.
- **[EFF-15]** A handler clause whose final action is `resume(expr)` (tail-resumptive) SHALL be compiled without stack capture or heap-allocated continuations (evidence-passing direct call).
- **[EFF-25]** On native targets, tail-resumptive handlers compile via evidence passing; non-tail-resumptive and `Async` handlers execute on lightweight fibers/segmented stacks. Fibers are spread over a pool of threads, one per core by default. Values that several tasks can reach SHALL use thread-safe reference counts; other values SHOULD use ordinary ones.
- **[EFF-26]** On the JS target, clauses that end in `resume(x)` become direct calls. Only functions that can be paused are compiled differently, to generators that the runtime drives; all others remain ordinary JS functions. None of this is visible in Asterion source.
- **[MODE-07]** On native targets, `local` allocations MAY be placed directly on the call stack (or region arena) with deterministic frame-exit deallocation.
- **[MODE-28]** On the JS target, `local`, `unique`, and `once` are statically enforced identically to native targets, then erased to standard JS values at codegen (preserving identical compile-time guarantees across both targets).
- **[MODE-29]** **No Reference Cycles:** Values are immutable or have a single owner, and closures that share a `mut` variable cannot be stored beyond its block (`[MODE-20]`), so values SHALL NOT form reference cycles on the heap. Channels are the one exception, since a channel can be sent through itself; emptying them when their scope exits (`[EFF-23]`) breaks such cycles.
- **[MODE-31]** **Cyclic Graphs:** Cyclic graph structures SHALL be represented via arena/index-based patterns (e.g., `unique Array[Node]` with an opaque `NodeId`) or adjacency maps rather than cyclic pointers.
- **[EXP-31]** **General & Mutual Tail Calls:** General and mutually recursive tail calls SHALL execute in constant stack space on Native targets (via Cranelift/LLVM tail-call conventions); general/mutual tail-call optimization is NOT guaranteed on the JS target in v1.
- **[EXP-43]** **Tail calls and `local`:** A call is not a tail call if it is passed a `local` value that belongs to the calling function, or anything that holds one, because the caller's memory must stay until the call returns. `local` values the function itself received as arguments are fine.
- **[EXP-44]** The compiler SHALL warn when a function calls itself in tail position but `[EXP-38]` or `[EXP-43]` prevents a tail call, since the recursion then uses stack space.
- **[MOD-26]** A module MAY have a separate file for each platform: `clock.native.ast` and `clock.js.ast` both define the module `clock`. The suffixes are `native`, `js`, `browser`, and `node`; the last two are more specific than `js` and take priority over it.
  - All files of one module SHALL have the same public declarations and signatures.
  - A module without a file for the platform being built is a compile-time error only if something imports it.

## Which System Effects Exist Where
| Effect | Purpose | Native | Browser | Server-side JS |
|---|---|---|---|---|
| `Async` | Tasks, channels, and timers | yes | yes | yes |
| `Console` | Standard input and output | yes | output only | yes |
| `Clock` | Current time | yes | yes | yes |
| `Random` | Secure random numbers | yes | yes | yes |
| `Env` | Arguments and environment variables | yes | no | yes |
| `Files` | File system | yes | no | yes |
| `Process` | Starting other programs | yes | no | yes |
| `Net` | Network connections | yes | HTTP and WebSocket only | yes |
| `IO` | Calls to foreign code | yes | yes | yes |
