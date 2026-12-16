# 04 — Algebraic Effects & Structured Concurrency

## 1. Effect Declarations
- **[EFF-01]** An effect defines a named set of abstract operations:
  `effect Http { fn get(url: String) -> String }`
- **[EFF-02]** Effects MAY be parameterized by types (e.g., `effect Fail[E] { fn raise(err: E) -> Never }`, `effect State[S] { fn get() -> S; fn put(s: S) -> Unit }`).
- **[EFF-03]** Effect operations are invoked using qualified syntax (`Http.get(url)`); invoking an operation requires the corresponding effect to be present in the enclosing function's effect row. If the row contains several versions of the effect, such as `State[i32]` and `State[String]`, the argument and expected result types decide which one is meant; if they do not, it is a compile-time error.
- **[EFF-44]** **Operations that can fail:** An operation MAY declare `Fail` in its signature. No other effect is allowed there. The caller then needs `Fail[X]` in its own row and can handle the failure of that one call. In the handler's clause, `resume` takes a `Result`: `resume(Ok(value))` returns normally, and `resume(Err(error))` raises the error where the operation was called.
  ```ml
  effect Db { fn query(query: Query) -> Array[Row] / {Fail[DbError]} }
  ```
  Without this, a clause could only stop everything inside the handler. One failed query would then end a whole server.

## 2. Effect Rows & Purity
- **[EFF-04]** Every function type carries an effect row following `/`: `fn(A) -> B / {Eff1, Eff2}`.
- **[EFF-05]** Omitting `/ { ... }` denotes a **pure** function (empty effect row `/ {}`).
- **[EFF-06]** A pure function SHALL NOT invoke any effect operation, perform ambient I/O, or call an effectful function unless all of its effects are locally handled inside the function body.
  - A pure function always gives the same result for the same arguments, except that it MAY panic or run forever.
  - The compiler MAY reorder, share, or skip pure calls only if the program's effects and panics stay the same and happen in the same order.
- **[EFF-07]** Effect rows are unordered sets: `/ {Http, Clock}` is equivalent to `/ {Clock, Http}`, and duplicate effects collapse. Type arguments are part of an effect's identity: `Fail[i32]` and `Fail[String]` are different effects, and a row MAY contain both.

## 3. Effect Polymorphism
- **[EFF-08]** Higher-order functions MAY be polymorphic over an effect row variable `E`. A row is written either as `E` alone or as `{Eff1, Eff2 | E}`, meaning the named effects plus whatever effects `E` stands for:
  ```ml
  fn map[A, B, E](items: local List[A], f: local fn(local A) -> B / E) -> List[B] / E
  fn catch[T, X, E](f: local once fn() -> T / {Fail[X] | E}) -> Result[T, X] / E
  ```
  At most one row variable MAY appear in a row, and it SHALL come last, after `|`.
- **[EFF-09]** A function MAY be passed wherever a function with more effects is expected, because it simply does not use the extra ones. In particular, a pure function fits everywhere.
- **[EFF-10]** Effect row variables in local closures and function calls SHALL be inferred automatically by the type checker.
- **[EFF-37]** **Naming a set of effects:** `effect App = {Db, Clock, Log}` gives a row a name. In a row, `App` then stands for its members: `/ {App, Net}` means `/ {Db, Clock, Log, Net}`. Such a name cannot be handled or performed itself.
- **[EFF-38]** **Row parameters of types:** A type MAY have a row as a parameter, as in `type Step[E] = | Paused(once fn(Unit) -> Step[E] / E) | Done`. Each type parameter is either a type or a row, decided by how it is used; using it as both is a compile-time error. A row is passed in braces: `Step[{Net}]`.

## 4. Handlers & Continuations
- **[EFF-11]** A `handle` expression intercepts all operations of one or more effects within its body and removes those effects from the resulting effect row:
  ```ml
  handle expr {
    Eff.op(arg) => resume(value)
    return v    => v
  }
  ```
- **[EFF-12]** Inside a handler clause, `resume(val)` resumes the suspended computation from the operation site with `val` and evaluates to the final result of the handled block. The handler stays in place for the rest of the computation, so later operations reach it too. Operations performed by a clause itself go to the handlers further out.
- **[EFF-39]** A `handle` expression SHALL have exactly one clause for every operation of each effect it handles. A missing or repeated clause is a compile-time error.
- **[EFF-13]** A handler clause that finishes without calling or saving `resume` **stops** the handled computation: the rest of that computation never runs, its pending `defer` expressions run per `[EXP-33]`, and the `handle` expression then returns the clause's value (e.g., converting `Fail.raise(e)` into `Err(e)`). Any operation MAY be stopped by its handler. An operation that returns `Never` can only be stopped; calling `resume` in its clause is a compile-time error.
- **[EFF-14]** Continuations are strictly **one-shot**: `resume` is a `once` function per `[MODE-21]`, so calling it more than once in the same handler invocation is a compile-time error. Multi-shot continuations are NOT supported.
- **[EFF-15]** A handler clause whose final action is `resume(expr)` (tail-resumptive) SHALL be compiled without stack capture or heap-allocated continuations (evidence-passing direct call).
- **[EFF-16]** A `handle` block MAY omit the `return v => v` clause; when omitted, the normal return value passes through unchanged.
- **[EFF-27]** **Saving `resume`:** A handler clause MAY save `resume` and finish, leaving the computation paused so it can be continued later. `resume` follows the closure rule `[MODE-20]`: if the handled computation or the handler's clauses use a `local` value or a `mut` variable from outside, `resume` cannot leave the block it belongs to. If they use none, it MAY be returned, stored, or sent anywhere a `once` function may go. This applies to every handler, including the standard `Async` scheduler.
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
  - Stopping may run cleanup that performs effects. Letting go of a `once` function whose type has effects therefore requires those effects to be allowed at that point. This includes `once` closures, because they may hold a paused computation. Ordinary functions never do, so libraries SHOULD prefer them for functions they store.
  - If the cleanup performs an operation whose handler saves `resume` again instead of calling it, the program panics.
- **[EFF-29]** **Handler clauses use up nothing from outside:** An operation clause runs once for every operation performed, and the `return` clause can run as well. A clause SHALL NOT consume a `unique` or `once` value declared outside the `handle` expression, unless that is a `mut` variable and the clause gives it a new value before it performs another operation, resumes, or finishes.
- **[EFF-30]** **Which handler catches an operation:** An operation goes to the nearest enclosing handler for exactly its effect, including type arguments. A handler only catches effects that the type of its body names:
  - Effects hidden in a row variable `E` pass through the handler, even if `E` turns out to stand for the same effect. To catch an effect of a function parameter, name it in the parameter's type, as in `{Fail[X] | E}`.
  - A handler for an effect that the type of its body does not name is a compile-time error.
  - If the body has several versions of the effect, the clause says which one it catches: `Fail[i32].raise(code) => ...`.
  - A function uses the handlers around the place where it is called, not where it was created. The same holds for a saved `resume`, apart from the handlers inside the paused computation itself.
  ```ml
  fn attempt[T, E](f: local fn() -> T / E) -> Option[T] / E {
    handle Some(f()) { Fail.raise(_) => None }   // error: the body does not name Fail
  }
  fn attempt_code[T, E](f: local fn() -> T / {Fail[i32] | E}) -> Option[T] / E {
    handle Some(f()) { Fail.raise(_) => None }   // catches only the named Fail[i32]
  }
  ```

## 5. Failure & `Result` Interop
- **[EFF-17]** The standard prelude defines `effect Fail[E] { fn raise(err: E) -> Never }`.
- **[EFF-18]** `expr?`, where `expr` is a `Result[T, X]`, gives the value inside `Ok`, or calls `Fail.raise(error)` for an `Err`. This is its only meaning, also in functions that return a `Result`.
  - It requires `Fail[X]` in the effect row, with exactly the error type `X`. A row may list several, so errors need no conversion; use `map_err` to change one.
  - To do the same for an `Option`, use `option.or_fail(error)`.
- **[EFF-40]** **`Fail` or `Result`:** The standard library uses `Fail` for functions that can fail, and `Result` where a failure is kept as data: stored, sent, or collected. `Result.catch` converts in one direction and `?` in the other.
- **[EFF-19]** `Result.catch(|| expr)` handles `Fail[X]` locally and returns `Result[T, X]`, passing any other effects of `expr` through to the caller. Its signature is the `catch` example in `[EFF-08]`. If `expr` can raise several kinds of `Fail`, the expected result type decides which one is caught; if it is not known, the compiler asks for an annotation.

## 6. Structured Concurrency (`Async`)
- **[EFF-20]** Concurrency is modeled via the standard `Async` effect rather than `async`/`await` keywords.
- **[EFF-21]** Child tasks SHALL be spawned inside an `Async.scope(|s| ...)` call; the scope SHALL NOT exit until all its tasks have completed or been cancelled. Cancelling a task stops it, and its pending `defer` expressions SHALL finish before the scope exits.
  ```ml
  fn scope[T, E](body: local once fn(local Scope[E]) -> T / {Async | E}) -> T / {Async | E}
  fn spawn[T, E](scope: local Scope[E], task: once fn() -> T / {Async | E}) -> local Task[T] / {Async}
  fn start[E](scope: local Scope[E], task: once fn() -> Unit / {Async | E}) -> Unit / {Async}
  fn wait[T](task: local Task[T]) -> T / {Async}
  ```
  `start` is `spawn` for a task whose result nobody needs.
  A task uses the handlers around `Async.scope`, not those around the `spawn` or `start` call, because it may outlive them.
- **[EFF-22]** Tasks that outlive every scope do not exist. Work that should run as long as the program does belongs in a scope in `main`.
- **[EFF-41]** **Timers:** `Async.sleep(duration)` waits. `Async.timeout(limit, body)` returns `Some(result)`, or cancels `body` and returns `None` when the time is up:
  ```ml
  fn timeout[T, E](limit: Duration, body: local once fn() -> T / {Async | E}) -> Option[T] / {Async | E}
  ```
- **[EFF-23]** **Channels:** Tasks communicate through `Channel[T]` values, created for a scope with a fixed capacity:
  ```ml
  fn channel[once T, E](scope: local Scope[E], capacity: usize) -> Channel[T] / {Async}
  fn send[once T](channel: Channel[T], value: T) -> Result[Unit, Closed] / {Async}
  fn receive[once T](channel: Channel[T]) -> Option[T] / {Async}
  fn close[once T](channel: Channel[T]) -> Unit / {Async}
  ```
  - `send` waits while the channel is full. Values arrive in the order they were sent, and each goes to one receiver.
  - After `close`, `send` returns `Err(Closed)`, and `receive` returns the remaining values and then `None`.
  - When its scope exits, a channel is closed and emptied.
  - What can be sent is defined in `[MODE-27]`.
- **[EFF-42]** **Replies:** `Async.reply()` returns a pair: a `once` function that sends one value, and an `Answer[T]` to wait on. If the function goes away without being called (`[EFF-28]`), waiting returns `None`. An actor can therefore never leave its caller waiting by forgetting to reply.
  ```ml
  type Message = | Balance(once fn(Money) -> Unit / {Async}) | Deposit(Money)

  let (reply, answer) = Async.reply()
  account.send(Balance(reply))?
  let balance = answer.wait()
  ```
- **[EFF-43]** **Deadlock:** If every task in the program is waiting for another task, and no timer or outside event can wake one, the program panics with a list of what each task is waiting for.
- **[EFF-24]** Because `Async` is a standard effect, test suites MAY install a deterministic single-threaded scheduler handler to test concurrent and actor-style code without wall-clock flakiness.
- **[EFF-31]** **What a task may capture:** The function passed to `spawn` or `start` is a `once` function and SHALL NOT be `local`. A task therefore cannot use `mut` variables or `local` values from outside. A captured `unique` value moves into the task. Tasks share results by returning them or through a `Channel`.
  ```ml
  let mut total = 0
  Async.scope(|s| {
    s.start(|| { total = total + 1 })   // error: total is a mut variable from outside
  })
  ```
- **[EFF-32]** **Tasks run in parallel:** On native targets, tasks MAY run at the same time on different cores. Programs SHALL NOT rely on the order in which tasks make progress, except where a channel or `wait` fixes it. On JS, tasks take turns on one thread. The same compile-time rules apply on every target.
- **[EFF-33]** **Variables used by handlers:** Tasks on different cores can reach the same handler. If an operation clause uses a `mut` variable from outside the `handle` expression:
  - The handled computation SHALL NOT use that variable, directly or through a closure that shares it. When the compiler cannot tell, it SHALL reject the program. The `return` clause and code after the `handle` expression MAY use it.
  - The handler deals with one operation at a time. Its turn lasts until the clause calls `resume`, finishes, or waits. Handlers that use no outside `mut` variable have no such limit.
  ```ml
  let mut count = 0
  handle work() {
    Counter.inc() => { count = count + 1; resume(()) }
  }
  Console.print("${count}")   // fine: work has finished
  ```
- **[EFF-34]** **Handlers that pause:** A handler outside a scope can answer or stop a task inside it, but cannot pause it, because the other tasks keep running. Therefore, if a clause saves `resume` or does anything after calling it, the effect row of the handled computation SHALL NOT contain `Async` or a row variable. Handlers for `Async` itself, such as a test scheduler, are exempt.
- **[EFF-35]** **When a task fails:** If a handler outside the scope stops a task, for example because the task raised a `Fail`, it stops the whole computation it handles:
  - Every other task in the scope is cancelled. Once all of them have run their pending `defer` expressions, the code around the scope is stopped too, and the `handle` expression returns the clause's value.
  - If several tasks cause a stop, the first clause to finish decides the value, and the others are discarded.
  - To keep one task's failure from affecting the others, handle it inside the task, e.g. with `Result.catch`.
- **[EFF-36]** **When cancellation takes effect:** A waiting task is cancelled immediately. A running task is cancelled at its next `Async` operation, or when it performs an operation on a handler that has already stopped. Long computations can call `Async.check()` to allow cancellation. `[EXP-36]` still protects deferred expressions.

## 7. Target Semantics (Native & JS)
- **[EFF-25]** On native targets, tail-resumptive handlers compile via evidence passing; non-tail-resumptive and `Async` handlers execute on lightweight fibers/segmented stacks. Fibers are spread over a pool of threads, one per core by default. Values that several tasks can reach SHALL use thread-safe reference counts; other values SHOULD use ordinary ones.
- **[EFF-26]** On the JS target, clauses that end in `resume(x)` become direct calls. Only functions that can be paused are compiled differently, to generators that the runtime drives; all others remain ordinary JS functions. None of this is visible in Asterion source.
