# Asterion spec review, 2026-12-15

Scope: `design.md`, `spec/01`–`08`, and `formal/` as of 23:38. `engineering/` was read but not reviewed.

**How findings were checked.** S1–S5 and M1 have machine-checked counterexamples in `ModeHoles.lean` (no `sorry`). Everything else is reasoned from the spec text; there is no compiler to run it against. Example programs use guessed syntax where the spec defines none.

**Severity.** *Unsound*: a stated guarantee is false. *Contradictory*: two rules disagree. *Underspecified*: two implementers would diverge. *Design*: coherent, but works against the mission. *Polish*: small.

## Verdict

The foundation is good: strict ML core, tracked effects, acyclic modules, no ambient authority. The Lean model proves real type safety, with no `sorry`. The trouble is concentrated where effects meet modes. The model does not prove mode safety, and its mode guarantees are false as written. The spec inherits most of those problems or is silent on them.

Separately, the spec is not yet implementable: basic surface forms (record construction, field access, indexing, operator precedence, program entry) have no rules.

## Decisions taken (2026-12-15, applied to `spec/`)

1. No abort marker. Any handler may stop an operation; one returning `Never` can only be stopped (`[EFF-13]`).
2. Cleanup uses `defer`, not `bracket` (`[EXP-32]`–`[EXP-38]`, `[MODE-25]`).
3. `linear` is cut from v1.
4. Call-once functions are tracked with `once` (`[MODE-21]`).
5. Rows extend as `{Fail[X] | E}` (`[EFF-08]`).
6. Paused code may go anywhere unless it uses `local` values, and is stopped when its single owner goes away (`[EFF-27]`, `[EFF-28]`). Functions may return containers of their `local` arguments (`[MODE-06]`, `[MODE-32]`).
7. Handler clauses may not use up `unique` or `once` values from outside (`[EFF-29]`). This closes S4; the `once` proof needs it.

8. The grammar is in `spec/09-grammar.md`, with method calls, indexing, assignment, and tagged templates in `[EXP-07]`, `[EXP-29]` and `[EXP-39]`–`[EXP-42]`. This resolves U3, U4, U6 and U22, and U21 except for `forall`.
9. Handlers catch only effects their body's type names (`[EFF-30]`). This resolves S9.
10. Tasks run in parallel and cannot capture `mut` variables; handlers shared by tasks are protected (`[EFF-31]`–`[EFF-34]`, `[MODE-20]`). Failure and cancellation are defined in `[EFF-35]` and `[EFF-36]`. This resolves S8 and U12.
11. A call that passes the caller's own `local` values is not a tail call (`[EXP-43]`). This resolves S10.
12. Opaque types decode through a validating function (`[MOD-17]`, `[MOD-21]`). This resolves S11.
13. Programs start at `main`, and the runtime supplies a fixed list of system effects (`spec/10-programs.md`, `[FFI-22]`). This resolves U2 and U15.
14. A panic in any task ends the whole program (`[MODE-26]`). This resolves U13.
15. `unique` values can be read without consuming them (`[MODE-33]`–`[MODE-35]`). This resolves U5.
16. Traits have associated types, conditional implementations, required traits, and default methods, but no type parameters (`[TYP-34]`–`[TYP-38]`). This resolves U7, and lets tagged templates mix value types (`[EXP-29]`).
17. Schema evolution needs no language feature beyond `[TYP-39]`: upgrades are ordinary functions over a sum type of versions, and compatibility checking is a tool. Typed API calls are specified in `spec/11-remote.md`.
18. Generic functions are shared on JS and copied per type on native (`[TYP-31]`). This resolves D8 for JS.

19. The remaining findings were closed on 2026-12-16: U8–U11, U14, U16–U21, C2, C3, C9, C10, D4–D7, S7 and S12. See `2026-12-16-overnight-decisions.md`.

Decisions 8–19 are not covered by the Lean model.

In the spec, decisions 1–7 resolve S3, S4, S5, S6 (for `linear`), U1, C1, C8, D1, D2 and D3, and makes S1 and S2 moot.

The Lean model in `formal/` was updated to match: `linear` is gone and `once` is in. It proves type safety, that no reference into a block's memory leaves the block (`no_escape_anywhere`), and that a once-only value is never duplicated (`once_safety`). `Cleanup.lean` is a separate, untyped ownership model that proves every `defer` runs exactly once, including in paused code that is never continued (`cleanup_exactly_once`). Not modelled: effects performed by cleanup, `panic`, assignment, generics (`[MODE-32]`), and `unique` non-aliasing.

The text below is the original review. `ModeHoles.lean` targets the original model and no longer compiles, as intended; `formal/CoreAsterion/Examples.lean` now shows the same kinds of program being rejected.

## Decisions needed first

1. **How does an effect say it can abort?** Recommended: mark it per operation in the `effect` declaration, and check handlers against it. (S2, D1)
2. **What runs when a continuation is dropped?** Recommended: dropping it unwinds it and runs registered cleanup, through one primitive `bracket`. (D2)
3. **Does `linear` stay in v1?** Recommended: cut it from the surface language. Its two showcase uses do not work today. (D3)
4. **How are one-shot closures tracked?** Recommended: a separate `once`/`many` property of functions, not `unique`. (S3)
5. **How are effect rows extended?** Recommended: `/ {Fail[X] | E}`. Without it, handler functions have no type. (U1)

---

## 1. Unsound

### S1. Linear values are dropped when an argument aborts
`[MODE-12]` `[MODE-24]` `[ARC-17]`, `Typing.lean` `tApp` · proof `h1_typed`, `h1_drops`

`tLet` forbids live linears across an aborting computation. `tApp` has no such guard:
```
handle { let x: linear = ...; x(Fail.raise(())) } { Fail.raise(_) => () }
```
This is well typed and reduces to `()`, with `x` never consumed. By inspection, `tPair` has the same gap, as does `tHandle` (clause resources are live while the body runs).

**Fix:** add the guard to every rule that splits a context and evaluates one part while the other is live.

### S2. A perform and its handler can disagree about aborting
`[MODE-24]` `[EFF-13]`, `tPerform`/`tHandle`/`handlePerform` · proof `h2_typed`, `h2_drops`

`canAbort` is written at both the perform and the handler, but they are matched by name only. A perform tagged `canAbort = false` passes the linear guard and is then caught by a handler that drops `resume`.

**Fix:** move `canAbort` into the effect signature so there is one source of truth. The spec has the same gap in a different form; see D1.

### S3. One-shot closures can be called repeatedly
`[MODE-17]` `[MODE-21]`, `tLam` · proof `h3_typed`

A closure capturing a `unique` value must run at most once. But `[MODE-17]` lets `unique` weaken to `aliased`, so the closure becomes freely callable:
```
let f = || consume(arr)   // captures unique arr
let g: aliased = f        // allowed by MODE-17
g(); g()                  // consumes arr twice
```
With in-place reuse this is use-after-free on native. `tLam` even types the closure as `aliased` directly.

**Cause:** "I hold the only reference" and "may be called only once" weaken in opposite directions. OxCaml keeps them on separate axes (`unique`/`aliased` and `once`/`many`) for this reason.

**Fix:** add `once`/`many` on function types. Capturing a `unique` forces `once`, and `once` never weakens to `many`.

### S4. Handler clauses can consume the same resource twice
`[EFF-11]` `[EFF-12]`, `tHandle` · proof `h4_typed`, `h4_twice`

The operation clause and `return` clause are typed as alternatives sharing one context. With deep handlers both run: resuming reaches `return`, then control comes back to the operation clause.
```
handle Ask.ask() {
  Ask.ask() => { resume(()); close(x) }
  return _  => close(x)              // x closed twice
}
```
An operation clause can also run many times, once per perform.

**Fix:** handler clauses may not capture `unique` or `linear` values. State carried across operations needs an explicit handler parameter.

### S5. `resume` smuggles `local` values out of their region
`[MODE-04]` `[MODE-20]` `[EFF-14]`, `Eff.resumeMode` · proof `h5_typed`, `h5_escapes`

`resume` is always `global`, even when the suspended body holds `local` values. A clause can return a closure over `resume`, and the result leaves the region still referencing the dead frame. The spec never gives `resume` a mode, though `[EFF-14]` acknowledges it may escape.

**Fix:** make `resume` `local` to its clause in v1. Schedulers that store continuations then need a trusted runtime primitive, which is a reasonable trade.

### S6. Linear values escape through containers and generics
`[MODE-12]` `[MODE-16]` `[TYP-14]`

No rule says what happens when a linear type sits inside an ordinary one:
```
fn ignore[T](x: T) -> Unit { () }
ignore(tx)                 // T = Transaction: dropped
let b = Some(tx)           // is Option[Transaction] linear?
```
In Lean, `Ty.lin` has no introduction rule and no effect on modes, so `[MODE-16]` is not modelled at all.

**Fix:** a type containing a linear type is linear, and type parameters reject linear types unless marked. `unique` fields inside aliased records need a rule too.

### S7. Reference cycles are constructible
`[MODE-29]` `[EFF-23]`

`[MODE-29]` relies on there being no shared mutable state, but a channel is exactly that:
```
type Msg = | Link(Channel[Msg])
ch.send(Link(ch))          // the queue now holds itself
```
The channel leaks under reference counting. A suspended fiber holding the channel it waits on can do the same.

**Fix:** weaken the guarantee to exclude channels and fibers, and tie their lifetime to `Async.scope`, which frees queues on exit.

### S8. Data races through captured variables
`[EFF-21]` `[EFF-23]` `[MODE-27]`

Thread-safety rules cover values *sent over channels* but not values *captured by a spawned task*. Nothing rejects two fibers assigning the same captured `let mut counter`. The spec also never says whether closures capture `mut` bindings by value or by reference; by reference would undermine `[MODE-29]` as well.

**Fix:** apply the `[MODE-27]` rules to spawn captures, and forbid `global` closures from capturing `mut` bindings.

### S9. Effect handlers can catch the wrong effect
`[EFF-02]` `[EFF-07]` `[EFF-08]`

```
fn attempt[T, E](f: fn() -> T / E) -> Option[T] / E {
  handle Some(f()) { Fail.raise(code) => None }   // meant for our own Fail[i32]
}
```
If `f` raises `Fail[String]`, does this handler catch it? Matching by name, as Lean does, would treat a `String` as an `i32`. Even when types agree, the helper silently swallows its caller's failures. Rows being sets makes the two cases indistinguishable.

**Fix:** match on the full instantiated effect. Allow duplicate labels, so that a handler removes only its own, or use lexically scoped handlers. Also say whether `{Fail[A], Fail[B]}` is legal and how `State.get()` picks an instance.

### S10. Tail calls can free a live `local`
`[EXP-30]` `[EXP-31]` `[MODE-06]` `[MODE-07]`

A tail call must release the caller's frame. Passing a stack-allocated `local` in tail position is legal, so the callee would read freed memory. The two rules cannot both hold.

**Fix:** reject tail calls that pass a `local` from the current region, or state that such calls are not tail calls.

### S11. `deriving (Codec)` bypasses smart constructors
`[MOD-14]` `[MOD-17]` `[TYP-27]`

```
pub opaque type Email = String deriving (Codec)
```
The forwarded decoder builds an `Email` from any string, skipping validation. That defeats "parse, don't validate" at the wire, where it matters most.

**Fix:** split `Codec` into `Encode` and `Decode`. Opaque types may derive `Encode`; `Decode` requires a named validating function.

### S12. Generic types can expand forever
`[TYP-31]` `[TYP-32]`

Only recursive *functions* are restricted. `type Nested[T] = | Nil | Cons(T, Nested[(T, T)])` is legal and has no finite monomorphization.

**Fix:** extend `[TYP-32]` to types and to effect-row arguments, across mutual recursion.

---

## 2. Contradictory

| # | Rules | Conflict | Suggested resolution |
|---|---|---|---|
| C1 | `FFI-19`, `MODE-16` / `MODE-25` | File and database handles should be `linear`; they shall be scoped `local` handles and `linear` is reserved for other uses | Follow `MODE-25` |
| C2 | `MOD-19` / `EFF-17`, `TYP-23`, `EXP-19`, `EXP-28` | Prelude contains "only" a fixed list; other rules need `Fail`, `Add`, `Sub`, `Iter`, `Display` | One authoritative prelude list |
| C3 | `LEX-13` / `TYP-17` | Unsuffixed literals are `i32` and nothing widens, so `let x: i64 = 5` is an error as written | Literals take the expected type; `i32` only as fallback |
| C4 | `LEX-25` / `TYP-10` | Newlines end a construct and a leading `\|` does not continue it, so multi-line sum types do not parse | Define termination in the grammar, per construct |
| C5 | `LEX-25` / `EXP-17` | `else` on its own line is not a continuation | Add `else` |
| C6 | `LEX-25` / `EFF-19` | `\|\|` continues the previous line, but also starts a zero-argument closure | Same as C4 |
| C7 | `EFF-21` / `EXP-26` | `Async.scope { s => ... }` is not closure syntax | `Async.scope(\|s\| ...)` |
| C8 | `MODE-01` / `MODE-13` | Axes are "orthogonal", yet `linear` implies `unique` | Drop "orthogonal", list legal combinations |
| C9 | `ARC-07` / `TYP-31`, `ARC-14` | Trait dispatch is gone by Core, yet is monomorphized after Core | Say how Core represents trait evidence |
| C10 | `ARC-07` / `ARC-08` | Loops desugar into a Core with neither loops nor recursion | Add recursion and join points to Core |
| C11 | `FFI-01` / `EXP-05` | Example uses `mut` on a non-`unique` parameter | Fix the example |
| C12 | `ARC-10`, `ARC-17`, `ARC-18` / `formal/` | Claims about the model are not yet true; see section 5 | Mark as goals |

---

## 3. Underspecified

### Blocks implementation

- **U1. Effect rows cannot be extended.** `[EFF-08]` allows a row variable or a fixed set, never both. `Result.catch` from `[EFF-19]` needs "`Fail[X]` plus whatever else", so it cannot be typed. The same goes for every reusable handler, retry wrapper and test harness.
- **U2. No program entry point.** There is no `main`, no rule for which effects may remain at top level, and `IO` is used in `[FFI-01]` but never defined. "Effects are supplied by handlers" has no bottom.
- **U3. Missing surface forms.** No rule for record construction, named field access, array indexing, assignment to a field or element, method calls, unary operators, or type annotations on expressions. `[EXP-07]` permits only `ident = expr`, so the in-place mutation of `[MODE-10]` cannot be written.
- **U4. No precedence, associativity or grammar.** `a + b |> f` is ambiguous.
- **U5. No way to read a `unique` value without consuming it.** `[MODE-09]` says reading consumes, so `arr.len()` ends the life of `arr`. A borrowing rule (pass as `local`, keep ownership) is essential. `[MODE-15]` should also cover `unique` in loops.
- **U6. `[EXP-29]` is cut off mid-sentence.** The tagged-template rule is the basis of the injection-safety claim.
- **U7. Traits are too thin for the spec's own uses.** `Iter` needs an element type, but there are no associated types or trait parameters. Also missing: conditional impls, effects on trait methods, and overlap for generic impls (`[TYP-22]` compares only identical pairs).

### Would make implementations diverge

- **U8. Arithmetic.** Overflow, division by zero, shifts, float-to-int conversion, `usize` width on JS. JS needs `Math.imul` for exact `i32` multiplication, so this must be normative.
- **U9. Float equality.** Lawfulness of `Eq`, `Ord`, `Hash` with NaN and `-0.0`.
- **U10. Handler depth.** The spec never says deep or shallow. Lean assumes deep.
- **U11. Meaning of `?`.** When a function has both `Fail[E]` and a `Result` return type, which applies? Inside a closure, which function does it exit? Are error types converted?
- **U12. Cancellation.** Mentioned once in `[EFF-21]`. When is it delivered, what runs, and what happens to siblings when one task fails?
- **U13. `panic`.** "Aborts the fiber/process" must choose. If only the fiber dies, the fate of its channels and linears matters.
- **U14. Purity.** May pure functions panic or diverge? State it.
- **U15. Top-level `let`.** Initialization order, allowed effects, required annotations.
- **U16. Guards.** `[EXP-14]` permits "pure or the enclosing row", which restricts nothing. Consuming a `unique` value in a guard that then fails must be rejected.
- **U17. `pub` leaking `pub(pkg)`.** `[MOD-12]` bars only module-private types.
- **U18. Packages.** Used throughout but never defined: no manifest, dependency or versioning rules, or cross-package import syntax.
- **U19. JS boundary.** `[FFI-11]` omits functions, effectful exports, tuples, arrays, `List`, `Option` and `usize`. Nested `Option` collapses under `[FFI-06]`. Rejected promises are not covered by `[FFI-07]` or `[FFI-08]`. TypeScript callers can pass `3.7` as an `i32`.
- **U20. Undecided wording.** `Display` "(or `ToString`)" in `[EXP-28]`; "a warning or error" in `[EXP-15]`; "fixed or growable" in `[TYP-30]`; "compile-time error (or runtime panic)" in `[EFF-14]`.
- **U21. Testing.** `test` is a keyword and a design pillar, but no rule defines tests or `forall`.
- **U22. Holes versus postfix `?`.** `[LEX-10]` and `[EFF-18]` share a token with no disambiguation rule.

---

## 4. Design

### D1. `[MODE-24]` is unusable without abort information in signatures
A caller cannot see which handler will be installed, so it can never "know" an effect is tail-resumptive. Conservatively, every effect then conflicts with every live linear. The rule also covers only direct operations, not calls to functions that perform them, nor unknown rows `E`.

**Recommend** declaring it per operation, with non-aborting as the default:
```
effect Http    { fn get(url: String) -> Response }   // handler must resume
effect Fail[X] { abort fn raise(err: X) -> Never }   // handler may drop
```
The compiler checks handlers against this, callers read it from the signature, and it matches the repaired Lean model. It is worth having even if `linear` goes.

### D2. Resource cleanup cannot be written
`[MODE-25]` relies on `Db.transaction` cleaning up on abort. The helper calls a callback with an unknown row `E`; when an outer handler drops the continuation, the helper's frame disappears with no chance to act. There is no `finally`, `defer` or destructor, so no library can implement the helper.

**Recommend** one primitive, `bracket(acquire, use, release)`, plus the rule that dropping a continuation unwinds it and runs pending releases. This also settles cancellation.

### D3. `linear` does not earn its place in v1
The spec gives two uses. Transactions are redirected to scoped helpers by `[MODE-25]`. Reply channels must survive the actor's work before replying:
```
let row = Db.find(id)      // effect while `reply` is live: MODE-24
reply.send(row)
```
That is rejected as written. It stays rejected after D1 if `Db` can fail or the task can be cancelled, which covers most real actors.

**Recommend** keeping `local` and `unique`, cutting `linear`, and having a dropped reply channel deliver an error to the waiter. "Resume exactly once" can be a local check on handlers. This removes S6, shrinks S1 and S2, and drops six or more rules.

### D4. `extern` without an effect clause silently claims purity
`[FFI-03]` makes the most dangerous assertion the one you get by forgetting. **Recommend** requiring either an effect row or an explicit `pure`.

### D5. Architecture is encouraged more than enforced
| Pattern | Today | Gap |
|---|---|---|
| Sans-IO | **Enforced** by purity | U14 |
| TEA | Supported; pure `update` is checked | Commands as data versus effects needs guidance |
| Hexagonal | Supported; effects make good ports | `[FFI-21]` says adapters "SHALL be isolated" but gives nothing to check |
| Event sourcing | Pure `decide`/`evolve` fits well | `Codec` has no versioning, defaults or stable tags, so renaming a variant breaks stored events |
| Actors | Partial | D3, S8, U12; mutual tail calls can overflow on JS |

**Recommend** package-declared layers (for example, `domain` may not import `adapter` or contain `extern`), and a stable wire name on variants and fields. These deliver the mission's "enforces at compile time" claim at low cost.

### D6. Two failure mechanisms without guidance
`Result` and `Fail` both work, and `?` bridges them. Libraries will split. **Recommend** a stated convention: `Fail` inside a computation, `Result` when failure is stored or crosses a boundary.

### D7. Effect names will accumulate in signatures
`[TYP-16]` requires explicit rows on every top-level function, and there are no row aliases. Adding logging to a leaf edits every caller. **Recommend** `effect alias App = {Db, Clock, Log}`, and inference for private functions with an editor action to write the row out.

### D8. Monomorphization pulls against the build-speed goal
Full monomorphization with no `dyn`, across every row-polymorphic function, multiplies code, and on JS adds bundle size against the "small bundles" goal. **Recommend** making it an optimization rather than observable semantics, so dev and JS builds can share code. This also softens S12.

### D9. Costs the spec should state
Immutable values shared between fibers need atomic reference counts on native. Persistent `List` as the default collection is slow on both targets. "Predictable performance" calls for saying so.

---

## 5. Formal model fidelity

**Proved:** progress, preservation and type safety for closed terms, plus handler reduction. This is solid.

**Not proved:** anything about modes. Preservation here works by copying closed values, so duplicating or dropping a linear value still typechecks. S1–S5 all coexist with the finished proof. Mode safety needs a semantics that tracks resources, such as a store with use counts and region lifetimes, where misuse gets stuck.

- **M1. One-shot closures are over-restricted.** A closure capturing both a linear and an ordinary value has no type at all (proof `h6`). This rejects nearly every useful linear closure. The capture check needs the reverse direction on the linearity axis.
- **M2. Coverage gaps.** No polymorphism, recursion, nominal types, traits, parameterized effects, row variables, mutation or concurrency. `[ARC-10]`'s "1-to-1" is not accurate. S9 and U1 sit in this gap.
- **M3. No executable oracle.** `[ARC-18]` needs a runnable checker and evaluator; `HasType` and `Step` are relations only.
- **M4. Multi-operation effects** are said to desugar to one operation over a sum, but the result type cannot then depend on the operation.

---

## 6. Polish

- `[LEX-25]` A line starting with `-` continues the previous expression. Warn on it.
- `[LEX-18]` Plain `{` interpolates in every string. Say whether that applies inside `"""`, where JSON and CSS live.
- `[LEX-11]` `module` is reserved but unused; `self` and `Self` are used but not reserved.
- `[LEX-08]` Types start uppercase, but `i32` and friends do not. Note the exception.
- `[EXP-08]` Every parameter name becomes public API. Consider opt-in labels.
- `[TYP-26]` `usize` is missing from the JSON encoding.

## 7. Suggested order of work

1. Settle the five decisions above.
2. Repair the Lean typing rules, then add a resource-tracking semantics and prove mode safety. Keep `ModeHoles.lean` as regression tests that must stop compiling.
3. Write the grammar and the missing surface forms (U3–U6).
4. Specify rows, entry point, traits and cancellation (U1, U2, U7, U12).
5. Sweep the contradictions and remaining gaps, then write the packages and testing chapters.
