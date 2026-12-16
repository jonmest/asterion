# Implementation Plan

How to build Asterion, in which order, and how to know that each step is done.

## 1. Approach
1. **Thin slices through the whole compiler.** Each milestone ends with programs that run, not with a finished layer. Problems between layers show up early, while they are cheap.
2. **Interpreter first, then JS, then native.** The interpreter defines what is correct (`[ARC-18]`). JS comes next, because it has a garbage collector and needs no calling conventions. Native needs reference counting, fibers, and a runtime, and by then it has two implementations to be compared with.
3. **The risky parts are tried out first** in throwaway experiments (section 3), before the design depends on them.
4. **Guardrails from the first commit.** Strict lints are easy to keep and hard to add later.
5. **Every rule has a milestone.** `rule-milestones.toml` assigns each rule in `spec/` to exactly one milestone, and `tools/spec_check` verifies that. A milestone is done when its rules have tests (`[GRD-17]`).

## 2. Overview
| | Milestone | What works at the end | Needs |
|---|---|---|---|
| M0 | Foundations | `just check` runs on an empty compiler | |
| M1 | Parser and formatter | `asterion fmt`; all code in `design/` parses | M0 |
| M2 | Small pure programs | `asterion check` and `run` in the interpreter; errors in the editor | M1 |
| M3 | JS output | The same programs run on Node | M2 |
| M4 | Traits, collections, packages, tests | `shop_api` and the shop's `domain` check, and their tests pass | M3 |
| M5 | Effects and cleanup | The shop's `app` passes its in-memory tests | M4 |
| M6 | Modes | `local`, `unique`, and `once` are enforced; Lean covers more | M5 |
| M7 | Tasks | `account_actor` runs on Node | M6 |
| M8 | JS interop, remote calls, UI | `shop_frontend` runs in a browser against a server on Node | M7 |
| M9 | Native, one thread | Everything up to M6 runs natively with Cranelift and LLVM | M6 |
| M10 | Native, parallel, with databases | `shop_backend` runs with Postgres and Kafka | M7, M9 |
| M11 | Version 1.0 | Stable language, documentation, published tools | all |

M7–M8 and M9 do not depend on each other, so two people can work on them at the same time. After M8 the language is useful for full-stack JS projects; that is the first point at which outside users make sense.

## 3. Experiments Before Building
Each experiment answers one question with throwaway code and ends in a decision record (`[WFL-04]`). None of the code is kept.

| | Question | Before | Stop and rethink if |
|---|---|---|---|
| E1 | What do checks, stop signals, and pausing cost on JS? | M3 | *Done, see below* |
| E2 | *Done, see below.* Can types, effect rows, and `local` callbacks be inferred together with clear error messages? Write the checker for a tiny language and try all examples in `[EFF-08]`, `[EFF-30]`, and `[MODE-40]`. | M2 | Ordinary `map` or `catch` calls need annotations |
| E3 | Does finding the handler by type (`[EFF-30]`) hold up? Model rows with type arguments and row variables in Lean, or test the E2 checker against a simple evaluator with random programs. | M5 | An operation reaches a handler that its type did not name |
| E4 | Do fibers, stop signals, and Cranelift tail calls work together on x86-64 and ARM64? | M9 | Tail calls cannot be combined with fiber stacks |
| E5 | Does switching a value to thread-safe reference counts (`[PAT-16]`) cost little enough? Compare with always using thread-safe counts on a tree benchmark. | M10 | The gain is below 10%; then always use the thread-safe form, which is simpler |

### Result of E2
Checked on 2026-12-16 with a throwaway checker for a small part of the language: 29 programs that should be accepted and 28 that should be rejected, including the examples of `[EFF-08]`, `[EFF-30]`, and `[MODE-40]`.

- **It works.** All 57 programs get the expected answer. Ordinary calls of `map`, `fold`, `catch`, `Async.scope`, and `spawn` need no annotations.
- **Annotations are needed in three places:** when the code in `Result.catch` can fail in several ways, when a row has several versions of an effect and nothing decides between them, and for a closure that is stored in a variable and uses a field or method of its parameter.
- **How rows are inferred:** a row variable collects the effects of all callbacks that mention it, without those that the parameter names. Choosing between several `Fail` types waits until the end of the function. Rows as type arguments, as in `Scope[E]`, have to be connected, so that the effects of a task reach the function around its scope.
- **It found a hole:** `[MODE-40]` let the `tx` of a transaction and the `s` of `Async.scope` escape. The rule is corrected.
- **Not covered:** traits, `unique`, and whether people who do not know the language understand the messages.

### Result of E1
Measured on 2026-12-16 with Node 26.1. These are small loops on one machine, so only the rough proportions matter.

| Operation | Time |
|---|---|
| `i32` addition in a loop, without and with overflow checks | 0.5 and 0.7 ns |
| `i32` multiplication, without and with overflow checks | 0.4 and 0.9 ns |
| `i64` addition with `BigInt`, without and with checks | 4.4 and 4.9 ns |
| Function call, without and with a stop signal | 3.2 and 5.2 ns |
| Call through a generator | 29 ns |
| Call through `async`/`await` | 48 ns |

**Conclusions:**
- Overflow checks (`[TYP-43]`) and stop signals (`[ARC-26]`) are cheap enough to have everywhere.
- Generators cost about nine times an ordinary call. Only functions that can really be paused may become generators (`[PAT-13]`), and `map` or `fold` with an ordinary callback must stay an ordinary function.
- `i64` is about nine times slower than `i32` on JS. The documentation should say so.

## 4. Milestones

### M0 — Foundations
**Goal:** a repository in which it is hard to do things wrong.
- `justfile` and `compiler/` with the strict configuration. Crates are created only when a milestone needs them.
- `asterion-span`: `FileId`, `TextRange`, `Symbol` and its table, `Anchor`, `Idx<T>` and `Arena<T>`, `UnorderedMap`, `UnorderedSet`. The symbol table is owned by the database and passed in, never global.
- `asterion-spec`: generated from `design/spec/` by `cargo xtask codegen`.
- `asterion-diag`: `Diagnostic`, `Severity`, `ErrorReported`, `ice!`.
- `asterion-render`: terminal and JSON output.
- `xtask`: `check` with layers (`[GRD-06]`), rule IDs (`[GRD-07]`), and file sizes (`[GRD-14]`); `codegen`; `spec-coverage`; `exceptions`.
- CI with the tiers of `[TST-08]`–`[TST-10]`, and `AGENTS.md` (`[WFL-11]`).
- First decision records: the choices in section 6.

**Done when:** `just check` passes locally and in CI; a deliberate violation of each guardrail is caught, checked once by hand; `asterion explain MODE-09` prints the rule.

### M1 — Parser and Formatter
**Goal:** every piece of Asterion code in this repository is read and printed correctly.
- `asterion-syntax`: lexer with string interpolation, event-based parser with Pratt precedence, lossless tree with `rowan`, typed accessors generated from a schema.
- Newline rules `[GRM-01]`–`[GRM-04]`, which are the hardest part: the lexer records newlines, and the parser decides.
- Error recovery at statement, declaration, and bracket boundaries.
- `asterion-fmt`, with a line width of 100.
- The test cases of `tools/spec_check` move to the parser tests.

**Done when:** all files in `design/examples/` and all code blocks in `design/` parse; the properties of `[TST-06]` hold for a million random inputs; parsing reaches at least 1 million lines per second. Then `tools/spec_check/parser.py` is deleted, and `cargo xtask check` uses the real parser.

**Measured on 2026-12-16:** everything but the speed is reached. The parser reads 0.4 million lines per second (see `decisions/0005-parser-and-formatter.md`).

### M2 — Small Pure Programs
**Goal:** the first program runs.
- Run experiment E2 first.
- **Done:** `asterion-resolve`: `ItemTree`, imports within one package, import cycles, name lookup. The inside of effects, traits, and implementations follows with the milestones that support them.
- **Done, except for effect rows:** `asterion-check`: bidirectional inference with unification for functions, records, sum types, tuples, closures, and generic functions; exhaustiveness; method calls; holes. Operators on numbers and `Bool` are built in until M4. Types with rows exist from the start, but only the empty row is accepted.
- `asterion-core`: IR, `core-lint`, text format. Lowering from checked code.
- `asterion-interp`: evaluator for Core, with overflow checks and a limit on steps for tests.
- `asterion-db`: Salsa queries around these passes, including the side table for positions (`[PAT-01]`).
- `asterion-cli`: `check` and `run`. `asterion-lsp`: diagnostics, hover, go to definition. Starting the editor support now proves that the incremental design works.

**Done when:** a set of 20 small programs, such as an expression evaluator and FizzBuzz, gives the expected results; the tests of `[TST-17]` show that a comment reruns only parsing; type errors have been read and improved by someone who did not write them.

### M3 — JS Output
**Goal:** the same programs run on Node.
- `asterion-mir`: structured MIR, lowering from Core, `mir-lint`.
- `asterion-codegen-js`: modules, source maps, `.d.ts`; loops for self-recursion, with a fresh binding for parameters that closures capture.
- Variables that can change, loops, floats, and `i64`.
- `runtime/js`: numbers, strings, panics, program start and exit.
- `asterion-oracle`: random programs, interpreter against JS (`[TST-07]`).

**Done when:** all M2 tests pass on Node; 100,000 random programs give the same result in both; TypeScript accepts the generated `.d.ts` files in strict mode.

### M4 — Traits, Collections, Packages, Tests
**Goal:** real domain code.
- Traits with associated types, conditional implementations, required traits, and default methods; `deriving`; opaque types.
- `stdlib/`: `Option`, `Result`, `List`, `Array`, `Map`, `Set`, `HashMap`, `HashSet`, text, `Decimal`, and JSON. From here on, the standard library is written in Asterion.
- `asterion-project`: manifest, `path` dependencies, workspaces, and layers.
- `asterion test` with property tests. Tests whose code has not changed are skipped (`[MOD-27]`).
- Tagged templates and interpolation with `Display`.

**Done when:** `shop_api` (without `deriving (Remote)`) and `shop_backend/src/domain` check and pass their tests in the interpreter and on JS; the JSON format has a conformance test for every row of `[TYP-26]`; every function in the standard library is documented and tested.

### M5 — Effects and Cleanup
**Goal:** the feature that makes Asterion different.
- Run experiment E3 first.
- Rows in inference, aliases, operations that can fail, and the rules for finding handlers.
- `handle`, `resume` in tail position, stopping, `defer`, and `?`. Saving `resume` comes with M7.
- MIR: handlers as hidden parameters, stop signals, and explicit cleanup paths, checked by `mir-lint`.
- System effects `Console`, `Env`, `Clock`, `Random`, and `Files` on Node.

**Done when:** `shop_backend/src/app` passes its in-memory tests; random programs with handlers and `defer` agree between interpreter and JS, including the order of cleanup; a pure function compiles to the same JS as before M5.

### M6 — Modes
**Goal:** the safety promises are checked.
- `asterion-modes`: `local`, `unique`, `once`, borrowing, closures, matching, and inference of `unique`.
- Safety checks in the interpreter (`[TST-15]`).
- Lean: add `mut` variables with shared closures, then borrowing of `unique`, following the order in `formal/README.md`.
- Messages for mode errors get special care. They should show where a value was used up or borrowed, and propose `copy` or a different order.

**Done when:** every example in `05-modes.md` behaves as described; a million random accepted programs trigger none of the interpreter's safety checks; the Lean proofs cover `[MODE-20]` completely; existing code without mode annotations still compiles, apart from real errors.

### M7 — Tasks
**Goal:** concurrent programs on one thread.
- Saving `resume`, pausing on JS with generators, and the two versions of functions with row variables.
- `Async`: scopes, channels, replies, timers, cancellation, and deadlock detection.
- The test scheduler, which runs tasks in a random but repeatable order. It finds the mistakes that parallel execution will bring in M10.

**Done when:** `account_actor` runs on Node; for each rule in `[EFF-31]`–`[EFF-36]` there is a test that passes under 1,000 different schedules.

### M8 — JS Interop, Remote Calls, UI
**Goal:** a full-stack application.
- `extern "js"` with checked values, promises, and files per platform.
- `std/http`, `deriving (Remote)`, `asterion schema`, and OpenAPI export.
- `ui`: rendering, events, commands, small local state, and wrapped JS components. Start with a virtual DOM, because it is simple and can be replaced without changing user code.
- The editor support becomes complete: completion, renaming, and quick fixes.
- Project lints (`[TOL-01]`), and `asterion debug` with recording and replaying (`[TOL-05]`–`[TOL-08]`).

**Done when:** `shop_frontend` works in a browser against a server on Node; breaking the API on purpose is caught by `asterion schema check`; the download for a hello-world page is under 20 kB compressed.

### M9 — Native, One Thread
**Goal:** fast programs without a JS engine.
- Run experiment E4 first.
- One copy of generic code per type, unboxed records, and memory layouts.
- Reference counting on MIR, with reuse of memory.
- `runtime/native`: memory, strings, numbers, panics, and growing stacks.
- Debug information, so that `asterion debug` works for native programs.
- `asterion-codegen-cranelift` for development, then `asterion-codegen-llvm` for releases.

**Done when:** all tests up to M6 pass on both native backends; no test leaks memory or frees it twice, checked with a counting allocator; a development build of the shop's domain takes under one second.

### M10 — Native, Parallel, with Databases
**Goal:** production backends.
- Run experiment E5 first.
- Fibers on several threads, thread-safe counts, and C calls on separate threads.
- `Net` with TLS, HTTP server and client, logs and traces with OpenTelemetry.
- Packages `postgres` (written in Asterion) and `kafka` (wrapping librdkafka).
- The package registry client, lock file, `asterion audit`, and checked version numbers with `asterion publish` and `asterion update` (`[PKG-14]`, `[PKG-15]`).

**Done when:** `shop_backend` runs against real Postgres and Kafka; killing it at random moments never loses or duplicates an order or payment; it runs for 24 hours under load with constant memory; ThreadSanitizer reports nothing in the runtime.

### M11 — Version 1.0
**Goal:** a language people can rely on.
- A guide, a reference generated from the spec, and documentation for the standard library.
- Security review of the runtime, decoding, and remote calls, with long fuzzing runs.
- The proof of `unique` non-aliasing, and an executable Lean model compared with the interpreter.
- Two or three real applications written by people other than the authors. Their problems decide what is still missing.

**Done when:** no rule is without a test, apart from those listed in `untestable.toml`; no known bug makes an accepted program unsafe; a compatibility promise is published.

## 5. The First Changes
Each line is one reviewable change (`[WFL-06]`). The order matters.

| | Change | Proof |
|---|---|---|
| 1 | Set up the configuration, add `layers.toml`, CI, and `AGENTS.md` | CI is green |
| 2 | `xtask check`: rule IDs, layers, file sizes | One failing example for each check |
| 3 | `asterion-span`: `Idx`, `Arena`, `Symbol`, `TextRange`, `Anchor` | Unit tests, size assertions |
| 4 | `xtask codegen` for `SpecRule`; `asterion-diag` | Snapshot of one diagnostic |
| 5 | `asterion-render` and `asterion explain` | Terminal snapshot |
| 6 | Lexer without interpolation | Tokens print back to the input |
| 7 | Lexer: strings, interpolation, tagged templates | Cases from `[LEX-16]`–`[LEX-20]` |
| 8 | Parser events, tree, and recovery, for empty files and `import` | Property tests of `[TST-06]` |
| 9 | Types and signatures | Function signatures in `design/` parse |
| 10 | Expressions with precedence | `cases/same_meaning.txt` |
| 11 | Statements, blocks, and newlines | `cases/statement_count.txt` |
| 12 | Patterns, `match`, `handle`, and control flow | `cases/statements_*.txt` |
| 13 | All remaining declarations | `cases/files_*.txt`, `design/examples/` |
| 14 | Formatter | Formatting twice changes nothing |
| 15 | Delete `parser.py`; `cargo xtask check` uses the real parser | `just check` |

## 6. Third-Party Libraries
Each is added with a decision record in the milestone that first needs it. Everything else needs a reason.

| Library | Used for | Why not our own |
|---|---|---|
| `salsa` | Incremental queries | Hard to get right, proven in rust-analyzer |
| `rowan` | Lossless syntax tree | The same |
| `rustc-hash`, `indexmap` | Maps | Small and stable |
| `text-size` | Positions in text | `rowan` uses it, so positions need no conversion |
| `insta`, `proptest` | Tests only | Standard tools |
| `cranelift-*` | Development builds | Years of work |
| `lsp-server`, `lsp-types` | Editor protocol | Boilerplate |
| `clap`, `toml`, `serde_json` | Command line and manifest, in drivers and `asterion-project` only | Standard tools |
| `tracing` | Logs | Standard tool |

Written ourselves: `Arena`, the type checker, all IRs, reference counting, and showing diagnostics.

## 7. Main Risks
| Risk | Sign | Answer |
|---|---|---|
| Types, rows, and modes together give messages nobody understands | People add annotations at random | E2; every error message is reviewed by a second person; fewer features rather than worse messages |
| The mode rules have a hole | The interpreter's safety checks fire | `[TST-15]` from M6 on, Lean for the riskiest rules, and `[WFL-03]` |
| The language keeps growing | New rules are added faster than tests | `[WFL-02]`, and the ratchet on untested rules |
| Fibers and reference counts are harder than expected | M9 and M10 slip | M8 is already a useful product without them |
| One person knows everything | Reviews become a formality | Decision records, small changes, and written rules |
