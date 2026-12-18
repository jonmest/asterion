# Tasks: Doing Several Things at Once

**What:** Parallel tasks, channels, timers, and cancellation. Also `resume` that is saved for later, which tasks are built on.

**Why later:** Everything else has to work first, and these rules are the hardest to get right.

**Come back when:** Basic effects run, and a program needs to wait for two things at once.

## Rules
- **[EFF-20]** Concurrency is modeled via the standard `Async` effect rather than `async`/`await` keywords.
- **[EFF-21]** Child tasks SHALL be spawned inside an `Async.scope(fn(s) ...)` call; the scope SHALL NOT exit until all its tasks have completed or been cancelled. Cancelling a task stops it, and its pending `defer` expressions SHALL finish before the scope exits.
  ```ml
  fn scope[T, E](body: local once fn(local Scope[E]) -> T does (Async, E)) -> T does Async, E
  fn spawn[T, E](scope: local Scope[E], task: once fn() -> T does (Async, E)) -> local Task[T] does Async
  fn start[E](scope: local Scope[E], task: once fn() -> Unit does (Async, E)) -> Unit does Async
  fn wait[T](task: local Task[T]) -> T does Async
  ```
  `start` is `spawn` for a task whose result nobody needs.
  A task uses the handlers around `Async.scope`, not those around the `spawn` or `start` call, because it may outlive them.
- **[EFF-22]** Tasks that outlive every scope do not exist. Work that should run as long as the program does belongs in a scope in `main`.
- **[EFF-41]** **Timers:** `Async.sleep(duration)` waits. `Async.timeout(limit, body)` returns `Some(result)`, or cancels `body` and returns `None` when the time is up:
  ```ml
  fn timeout[T, E](limit: Duration, body: local once fn() -> T does (Async, E)) -> Option[T] does Async, E
  ```
- **[EFF-23]** **Channels:** Tasks communicate through `Channel[T]` values, created for a scope with a fixed capacity:
  ```ml
  fn channel[once T, E](scope: local Scope[E], capacity: usize) -> Channel[T] does Async
  fn send[once T](channel: Channel[T], value: T) -> Result[Unit, Closed] does Async
  fn receive[once T](channel: Channel[T]) -> Option[T] does Async
  fn close[once T](channel: Channel[T]) -> Unit does Async
  ```
  - `send` waits while the channel is full. Values arrive in the order they were sent, and each goes to one receiver.
  - After `close`, `send` returns `Err(Closed)`, and `receive` returns the remaining values and then `None`.
  - When its scope exits, a channel is closed and emptied.
  - What can be sent is defined in `[MODE-27]`.
- **[EFF-42]** **Replies:** `Async.reply()` returns a pair: a `once` function that sends one value, and an `Answer[T]` to wait on. If the function goes away without being called (`[EFF-28]`), waiting returns `None`. An actor can therefore never leave its caller waiting by forgetting to reply.
  ```ml
  type Message = Balance(once fn(Money) -> Unit does Async) | Deposit(Money)

  let (reply, answer) = Async.reply()
  account.send(Balance(reply))?
  let balance = answer.wait()
  ```
- **[EFF-43]** **Deadlock:** If every task in the program is waiting for another task, and no timer or outside event can wake one, the program panics with a list of what each task is waiting for.
- **[EFF-24]** Because `Async` is a standard effect, test suites MAY install a deterministic single-threaded scheduler handler to test concurrent and actor-style code without wall-clock flakiness.
- **[EFF-31]** **What a task may capture:** The function passed to `spawn` or `start` is a `once` function and SHALL NOT be `local`. A task therefore cannot use `mut` variables or `local` values from outside. A captured `unique` value moves into the task. Tasks share results by returning them or through a `Channel`.
  ```ml
  let mut total = 0
  Async.scope(fn(s) {
    s.start(fn() { total = total + 1 })   // error: total is a mut variable from outside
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
  Console.print_line("${count}")   // fine: work has finished
  ```
- **[EFF-34]** **Handlers that pause:** A handler outside a scope can answer or stop a task inside it, but cannot pause it, because the other tasks keep running. Therefore, if a clause saves `resume` or does anything after calling it, the effect row of the handled computation SHALL NOT contain `Async` or a row variable. Handlers for `Async` itself, such as a test scheduler, are exempt.
- **[EFF-35]** **When a task fails:** If a handler outside the scope stops a task, for example because the task raised a `Fail`, it stops the whole computation it handles:
  - Every other task in the scope is cancelled. Once all of them have run their pending `defer` expressions, the code around the scope is stopped too, and the `handle` expression returns the clause's value.
  - If several tasks cause a stop, the first clause to finish decides the value, and the others are discarded.
  - To keep one task's failure from affecting the others, handle it inside the task, e.g. with `try`.
- **[EFF-36]** **When cancellation takes effect:** A waiting task is cancelled immediately. A running task is cancelled at its next `Async` operation, or when it performs an operation on a handler that has already stopped. Long computations can call `Async.check()` to allow cancellation. `[EXP-36]` still protects deferred expressions.
- **[EFF-27]** **Saving `resume`:** A handler clause MAY save `resume` and finish, leaving the computation paused so it can be continued later. `resume` follows the closure rule `[MODE-20]`: if the handled computation or the handler's clauses use a `local` value or a `mut` variable from outside, `resume` cannot leave the block it belongs to. If they use none, it MAY be returned, stored, or sent anywhere a `once` function may go. This applies to every handler, including the standard `Async` scheduler.
  ```ml
  effect Wait { fn wait() -> Unit }
  type Step = Paused(once fn(Unit) -> Step) | Done

  fn start(task: fn() -> Unit does Wait) -> Step {
    handle task() {
      Wait.wait() => Paused(resume)
      return _    => Done
    }
  }

  fn run(task: fn() -> Unit does Wait) -> Unit {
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
- **[MODE-27]** Values sent across a `Channel[T]` SHALL be `global` and either immutable (`aliased`) or transferred by `unique` ownership; a `once` function is transferred the same way; sending a `local` value across a channel is a compile-time error.

## Proposal: a first part without `once`
This is a proposal, and nothing of it is decided. It is the smallest part of the rules above that lets a program wait for the network and do two things at once. It needs no `once` and no saved `resume`, because only the runtime continues code that waits.

### What is in it
- **`Async` is a system effect** (`[PRG-06]`), so `main` MAY have it, and the runtime handles it. A program cannot handle it itself in this part.
- **Time:** `std/clock` gets `Duration` with `Duration.millis(n)` and `Duration.seconds(n)`. `Async.sleep(duration)` waits (`[EFF-41]`).
- **Scopes and tasks**, as `[EFF-21]` and `[EFF-22]` say, with `scope`, `spawn`, `start`, and `wait`. The function of a task is an ordinary function, and the runtime calls it once:
  ```ml
  fn scope[T, E](body: local fn(local Scope[E]) -> T does (Async, E)) -> T does (Async, E)
  fn spawn[T, E](scope: local Scope[E], task: fn() -> T does (Async, E)) -> local Task[T] does Async
  fn start[E](scope: local Scope[E], task: fn() -> Unit does (Async, E)) -> Unit does Async
  fn wait[T](task: local Task[T]) -> T does Async
  ```
- **`Async.timeout(limit, body)`** (`[EFF-41]`) and **`Async.check()`** (`[EFF-36]`).
- **Cancelling and failing**, as `[EFF-35]` and `[EFF-36]` say: a task that fails cancels the others of its scope, and every `defer` of a cancelled task runs before the scope ends.
- **What a task may use** (`[EFF-31]`, without the word `once`): the function of a task SHALL NOT be `local`, so it cannot use a `mut` variable or a `local` value from outside.
- **Handlers around tasks** (`[EFF-33]`, `[EFF-34]`): both are checked on every target, also on JavaScript, where tasks take turns. Code that is correct there is then also correct on several cores.
- **A program in which every task waits for another one** panics with a list of what each waits for (`[EFF-43]`).
- **Tests:** A test has no effects, so it cannot call code with `Async`. `Async.simulate(body)` runs such code inside of a test: the tasks take turns in a fixed order, and `sleep` takes no time, because the clock jumps to the next timer. It gives the result of `body`. This replaces `[EFF-24]` until a program can handle `Async` itself.
  ```ml
  fn simulate[T, E](body: fn() -> T does (Async, E)) -> T does E
  ```

### What stays for later
- Channels (`[EFF-23]`, `[MODE-27]`) and replies (`[EFF-42]`): a reply is a function that is stored and called once, which needs `once`.
- Saved `resume` (`[EFF-27]`, `[EFF-28]`) and handlers for `Async` that a program writes (`[EFF-24]`).
- Tasks on several cores (`[EFF-32]`): they come with machine code.

Without channels, tasks share results only through `wait`. That is enough for requests to several servers at once, and for a server that starts a task for each connection. It is not enough for a task that others send messages to.

### How it is compiled to JavaScript
- A function whose effects include `Async` becomes a generator, and the runtime continues it when its timer or its answer from the network is there (`[EFF-26]`). All other functions stay as they are, so code without `Async` gets no slower.
- A function with a row variable, such as `map`, is compiled in both ways. Each call uses the one that its effects need.
- A function value can be an ordinary function where a function with `Async` is expected. Code that waits therefore asks at each call of a function value which kind it got.
- Cancelling a task ends its generator, which runs its `defer` expressions.
- The functions `async` and `await` of JavaScript are not used: they cannot be cancelled from outside, and each step would wait for a turn of the platform.

### How it is compiled to machine code
Tokio continues the tasks (decision 0020). Scopes, cancelling, and `defer` are a thin part on top of it.

### Order of work
1. The effect, `Duration`, `sleep`, the two ways to compile a function, and `main` with `Async`.
2. Scopes, tasks, `wait`, cancelling, and failing.
3. `timeout`, `check`, the checks of `[EFF-33]` and `[EFF-34]`, and the panic of `[EFF-43]`.
4. `simulate`.

`Http` and `Net` come after step 1 for one request at a time, and after step 2 for a server.

### Open
- Whether a task without `once` is good enough: nothing stops a library from calling the function of a task twice, only the runtime is known not to.
- The name `simulate`.
- Whether `once` should come back now, so that channels and replies can be in the first part.
