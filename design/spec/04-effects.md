# 04 — Algebraic Effects & Structured Concurrency

## 1. Effect Declarations
- **[EFF-01]** An effect defines a named set of abstract operations:
  `effect Http { fn get(url: String) -> String }`
- **[EFF-02]** Effects MAY be parameterized by types (e.g., `effect Fail[E] { fn raise(err: E) -> Never }`, `effect State[S] { fn get() -> S; fn put(s: S) -> Unit }`).
- **[EFF-03]** Effect operations are invoked using qualified syntax (`Http.get(url)`); invoking an operation requires the corresponding effect to be present in the enclosing function's effect row.

## 2. Effect Rows & Purity
- **[EFF-04]** Every function type carries an effect row following `/`: `fn(A) -> B / {Eff1, Eff2}`.
- **[EFF-05]** Omitting `/ { ... }` denotes a **pure** function (empty effect row `/ {}`).
- **[EFF-06]** A pure function SHALL NOT invoke any effect operation, perform ambient I/O, or call an effectful function unless all of its effects are locally handled inside the function body.
- **[EFF-07]** Effect rows are unordered sets: `/ {Http, Clock}` is equivalent to `/ {Clock, Http}`, and duplicate effects collapse.

## 3. Effect Polymorphism
- **[EFF-08]** Higher-order functions MAY be polymorphic over an effect row variable `E`. A row is written either as `E` alone or as `{Eff1, Eff2 | E}`, meaning the named effects plus whatever effects `E` stands for:
  ```ml
  fn map[A, B, E](xs: List[A], f: fn(A) -> B / E) -> List[B] / E
  fn catch[T, X, E](f: fn() -> T / {Fail[X] | E}) -> Result[T, X] / E
  ```
  At most one row variable MAY appear in a row, and it SHALL come last, after `|`.
- **[EFF-09]** A pure function (`fn(A) -> B`) is a subtype of any effectful function (`fn(A) -> B / E`) and MAY be passed wherever an effectful callback is expected.
- **[EFF-10]** Effect row variables in local closures and function calls SHALL be inferred automatically by the type checker.

## 4. Handlers & Continuations
- **[EFF-11]** A `handle` expression intercepts all operations of one or more effects within its body and removes those effects from the resulting effect row:
  ```ml
  handle expr {
    Eff.op(arg) => resume(value)
    return v    => v
  }
  ```
- **[EFF-12]** Inside a handler clause, `resume(val)` resumes the suspended computation from the operation site with `val` and evaluates to the final result of the handled block.
- **[EFF-13]** A handler clause that finishes without calling or saving `resume` **stops** the handled computation: the rest of that computation never runs, its pending `defer` expressions run per `[EXP-33]`, and the `handle` expression then returns the clause's value (e.g., converting `Fail.raise(e)` into `Err(e)`). Any operation MAY be stopped by its handler. An operation that returns `Never` can only be stopped; calling `resume` in its clause is a compile-time error.
- **[EFF-14]** Continuations are strictly **one-shot**: `resume` is a `once` function per `[MODE-21]`, so calling it more than once in the same handler invocation is a compile-time error. Multi-shot continuations are NOT supported.
- **[EFF-15]** A handler clause whose final action is `resume(expr)` (tail-resumptive) SHALL be compiled without stack capture or heap-allocated continuations (evidence-passing direct call).
- **[EFF-16]** A `handle` block MAY omit the `return v => v` clause; when omitted, the normal return value passes through unchanged.
- **[EFF-27]** **Saving `resume`:** A handler clause MAY save `resume` and finish, leaving the computation paused so it can be continued later. `resume` follows the closure rule `[MODE-20]`: if the handled computation or the handler's clauses use a `local` value from outside, `resume` cannot leave that value's block. If they use none, it MAY be returned, stored, or sent anywhere a `once` function may go. This applies to every handler, including the standard `Async` scheduler.
  ```ml
  effect Wait { fn wait() -> Unit }
  type Step = | Paused(once fn(Unit) -> Step) | Done

  fn start(task: fn() -> Unit / {Wait}) -> Step {
    handle task() {
      Wait.wait() => Paused(resume)
      return _    => Done
    }
  }

  fn run(task: fn() -> Unit / {Wait}) -> Unit {
    let mut step = start(task)
    while let Paused(go) = step { step = go(()) }
  }
  ```
- **[EFF-28]** **Paused code that is never continued:** Because `resume` is `once`, it always has exactly one owner. When that owner goes away without calling it, the paused computation is stopped and its pending `defer` expressions run.
  - An owner goes away when its variable's block ends, when the variable is assigned a new value, or when the container holding it goes away.
  - At the end of a block, this is ordered with the block's deferred expressions per `[EXP-34]`, as if by a `defer` placed where the owning variable was declared.
  - The compiler determines these points statically, so timing is the same on native and JS.
  - Stopping may run cleanup that performs effects. Letting go of a `once` function whose type has effects therefore requires those effects to be allowed at that point.
  - If the cleanup performs an operation whose handler saves `resume` again instead of calling it, the program panics.
- **[EFF-29]** **Handler clauses use up nothing from outside:** An operation clause runs once for every operation performed, and the `return` clause can run as well. A clause SHALL NOT consume a `unique` or `once` value declared outside the `handle` expression.

## 5. Failure & `Result` Interop
- **[EFF-17]** The standard prelude defines `effect Fail[E] { fn raise(err: E) -> Never }`.
- **[EFF-18]** The `?` postfix operator on a `Result[T, E]` value unwraps `Ok(v)` to `v` or invokes `Fail.raise(e)` on `Err(e)` (requiring `Fail[E]` in the enclosing effect row or a `Result[_, E]` return type).
- **[EFF-19]** `Result.catch(|| expr)` handles `Fail[X]` locally and returns `Result[T, X]`, passing any other effects of `expr` through to the caller. Its signature is the `catch` example in `[EFF-08]`.

## 6. Structured Concurrency (`Async`)
- **[EFF-20]** Concurrency is modeled via the standard `Async` effect rather than `async`/`await` keywords.
- **[EFF-21]** Child tasks SHALL be spawned inside an `Async.scope { s => ... }` block; the scope SHALL NOT exit until all spawned fibers have completed or been cancelled. Cancelling a fiber stops it, and its pending `defer` expressions SHALL finish before the scope exits.
- **[EFF-22]** Unstructured detached background tasks are NOT permitted in the core `Async` effect.
- **[EFF-23]** Fibers communicate via typed `Channel[T]` values; values sent across a channel SHALL satisfy the mode system's thread-safety rules (immutable/aliased or `unique` transfer, per `05-modes.md`).
- **[EFF-24]** Because `Async` is a standard effect, test suites MAY install a deterministic single-threaded scheduler handler to test concurrent and actor-style code without wall-clock flakiness.

## 7. Target Semantics (Native & JS)
- **[EFF-25]** On native targets, tail-resumptive handlers compile via evidence passing; non-tail-resumptive and `Async` handlers execute on lightweight fibers/segmented stacks.
- **[EFF-26]** On the JS target, tail-resumptive handlers compile to direct evidence-passing calls; `Async` and suspending effects lower to JS Promises / state-machine CPS transparently without exposing `async`/`await` in Asterion source.
