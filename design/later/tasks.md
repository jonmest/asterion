# Tasks: Doing Several Things at Once

**What:** Replies that cannot be forgotten, `resume` that is saved for later, and clauses that go on after `resume` around tasks.

**Why later:** Everything else has to work first, and these rules are the hardest to get right.

**Come back when:** Basic effects run, and a program needs to wait for two things at once.

## Rules
- **[EFF-42]** **Replies:** `Async.reply()` returns a pair: a `once` function that sends one value, and an `Answer[T]` to wait on. If the function goes away without being called (`[EFF-28]`), waiting returns `None`. An actor can therefore never leave its caller waiting by forgetting to reply.
  ```ml
  type Message = Balance(once fn(Money) -> Unit does Async) | Deposit(Money)

  let (reply, answer) = Async.reply()
  account.send(Balance(reply))?
  let balance = answer.wait()
  ```
- **[EFF-34]** **Clauses that go on after `resume`:** A clause that does more after `resume` goes on only once the whole handled code has ended (`[EFF-12]`). In a `handle` whose handled code can run tasks (`[EFF-33]`), the operation can come from a task, and the clause would go on after that task and every other one has ended, for every such operation. So such a `handle` SHALL NOT have a clause that does more after `resume`: one where the result of `resume` is used, code follows it, or a `defer` of the clause runs after it. A `handle` that handles `Async` itself is exempt.
  - *Open, for the owner.* A check was built and run on 2026-12-19. It rejected nothing in `examples/`, `stdlib/src`, or `design/examples`, and 20 clauses in 13 conformance tests: 16 only because a generic helper has a row variable in the handled code, as `capture_console[T, E]`, `counted[R, E]`, and `collect_queue[E]`, and 4 around code that names `Async`, in tests of `[EFF-12]` and `[EFF-26]`. A generic handler that collects after `resume` is a central idiom and has to stay.
  - The rule is about cost and surprise, not about safety: the parts after `resume` run one after another when the handled code ends, so no two of them run at the same time. In machine code each such operation keeps a stack until the end, which in a server under such a handler never comes, and a clause that measures a span measures until the end of everything.
  - The options: a bound on a row variable, such as `E: NoAsync` beside `NoFail` (`[EFF-45]`), that a helper writes when it collects after `resume`; a check at each call of such a helper that its row has no `Async`, passed on through other generic functions; or no rule, and the cost in machine code.
- **[EFF-27]** **Saving `resume`:** A handler clause MAY save `resume` and finish, leaving the computation paused so it can be continued later. A `handle` whose handled code can run tasks (`[EFF-33]`) SHALL NOT have such a clause, unless it handles `Async` itself: it can answer or stop a task, but not pause it, because the other tasks go on. `resume` follows the closure rule `[MODE-20]`: if the handled computation or the handler's clauses use a `local` value or a `mut` variable from outside, `resume` cannot leave the block it belongs to. If they use none, it MAY be returned, stored, or sent anywhere a `once` function may go. This applies to every handler, including the standard `Async` scheduler.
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

## What is in the specification
Waiting, timers, scopes, tasks, tasks in parallel and the handlers that they share, cancelling, time limits, locks, channels, publishers, the panic when every task waits forever, and `async.simulated` for tests are in `spec/04-effects.md`, section 6 (`[EFF-20]` to `[EFF-24]`, `[EFF-26]`, `[EFF-31]` to `[EFF-33]`, `[EFF-35]`, `[EFF-36]`, `[EFF-41]`, `[EFF-43]`, `[EFF-46]` to `[EFF-48]`). They need no `once`, because only the runtime continues code that waits: the function of a task is an ordinary function that the runtime calls once.

Channels need no `once` either. A value that is sent cannot change, so the sender and the receiver can both keep it. An array that the sender changed in place loses its mark when it is passed to `send` (`decisions/0022-arrays-changed-in-place.md`), so the next change on either side copies it once. A `local` value, and a closure that shares a `mut` variable, cannot be passed to `send` at all (`[MODE-05]`, `[MODE-20]`). So the worst that sending does is one copy, never two tasks that change the same array.

What stays here needs more:
- Replies: a reply is a function that is stored and called once, which needs `once`. What `once` adds is that the compiler sees when the reply goes away without being called, so the one who asked gets `None` at once. Until then, `inbox.ask` (`[EFF-56]`) makes a question with a channel for its answer, as `examples/account_actor` does. An actor that forgets to answer leaves the asker waiting, which `[EFF-43]` reports only if nothing else can wake the program.
- Saved `resume`, and handlers for `Async` that do more than answer `sleep`.
- Whether clauses that go on after `resume` may handle code that runs tasks (`[EFF-34]`).

## A test scheduler that tries other orders
`async.simulated` runs tasks in one fixed order (`[EFF-24]`), first in, first out, and switches only when a task waits. So a test sees one of the orders that `[EFF-32]` allows, and never the case where another task comes between two operations that do not wait. What it would need:
- **A seed:** `async.simulate_with(seed, body)`, or a seed given by `asterion test --orders 100`, picks which ready task runs next, and which of the timers that are due at the same moment fires first. The same seed gives the same run, and a failing test prints its seed.
- **More places to switch:** with `[EFF-31]` and `[EFF-33]`, tasks can only meet through operations: of a handler around their scope, whose clause has a turn, and of `Async` (channels, locks, publishers, `wait`). Switching at each of these is therefore enough to produce every result that tasks in parallel can produce. On JavaScript, a switch at an operation that is not of `Async` needs that operation to be called through the waiting copy of the code (`0021`), so under this scheduler every operation of a handler around a scope would count as one that can wait.
- **Searching:** trying random seeds finds most mistakes; a search that tries each different order of the operations of two or three tasks once (as Loom does for Rust) finds all of them in small tests.
