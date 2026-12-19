# `once`: Functions That May Be Called Once

**What:** A word for functions that may be called only once. The compiler checks this, also when they are stored or passed on.

**Why later:** In the language as it is now, only `resume` needs this, and one rule about `resume` is enough (`[EFF-14]`).

**Come back when:** A program needs a reply that cannot be forgotten (`[EFF-42]` in `tasks.md`), or a handler that saves `resume`. Both are functions that may be called only once, and they have to be stored and sent. Tasks and channels did not need it (`tasks.md`, "What is in the specification").

## Rules
- **[MODE-21]** **Call-once functions:** A closure that calls or passes on a captured `once` function is itself `once`: it SHALL be called at most once.
  - The compiler infers this for closures. It is written only in types, e.g. `fn run(f: once fn() -> Unit)`.
  - Calling, passing, or storing a `once` function uses it up. Using the same variable again on the same path is a compile-time error.
  - A value that contains a `once` function follows the same rule, so it cannot be shared to get a second call.
  ```ml
  fn run(task: once fn() -> Unit) -> Unit {
    let start = fn() task()   // task is once, so start is too
    start()
    start()                 // error: start was already used
  }
  ```
- **[MODE-32]** **Containers of `once` values:** A type parameter accepts types that contain `once` functions only if it is written `[once T]`. The body is then checked as if every `T` can be used only once, so it cannot copy one. `Option`, `Result`, and the standard containers SHALL be declared this way.
- **[EFF-29]** **Handler clauses use up nothing from outside:** An operation clause runs once for every operation performed, and the `return` clause can run as well. A clause SHALL NOT use up a `once` function declared outside the `handle` expression.
- **[EXP-37]** A deferred expression counts as a use at the end of its block: a `once` function it mentions SHALL NOT be used up earlier in the block.

Other rules would change as well: `resume` would become a `once` function (`[EFF-14]`), an ordinary function could be passed where a `once` one is expected (`[MODE-17]`), and guards could not use up `once` functions (`[EXP-14]`).
