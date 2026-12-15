# Proposal: paused code and containers of `local` values

Status: accepted and applied to `spec/` on 2026-12-16; `paused-code-and-containers.patch` is already in `formal/`. Since then, `once` and the cleanup in `[EFF-28]` have also been tested, so the "Not tested" list below is out of date; see the review for the current state. Replaces `[EFF-27]` and `[EFF-28]`, amends `[MODE-05]` and `[MODE-06]`, adds `[MODE-32]`.

## The problem

A scheduler must pause many tasks and keep them in one queue. Two rules prevent that:

1. `[EFF-27]` ties paused code to the block containing the `handle`. Each task needs its own `handle`, usually in a loop body or helper function, so its paused code can never reach a queue outside.
2. `[MODE-06]` says a function may not hold on to a `local` argument, so `Queue.push` cannot accept one.

## What becomes possible

```ml
effect Wait { fn wait() -> Unit }
type Step = | Paused(once fn(Unit) -> Step) | Done

fn start(task: fn() -> Unit / {Wait}) -> Step {
  handle task() {
    Wait.wait() => Paused(resume)
    return _    => Done
  }
}

fn keep(queue: Queue[once fn(Unit) -> Step], step: Step) -> Queue[once fn(Unit) -> Step] {
  match step {
    Paused(go) => Queue.push(queue, go),
    Done       => queue,
  }
}

fn run_all(tasks: List[fn() -> Unit / {Wait}]) -> Unit {
  let mut waiting = Queue.new()
  for task in tasks { waiting = keep(waiting, start(task)) }
  while let Some((go, rest)) = Queue.pop(waiting) {
    waiting = keep(rest, go(()))
  }
}
```

Application code never writes `once` or `local` for this. Only libraries such as `Queue` do.

## Proposed rules

**[EFF-27] Saving `resume` (replaces the current rule).** A handler clause MAY save `resume` and finish, leaving the computation paused. `resume` follows the closure rule `[MODE-20]`: if the handled computation or the handler's clauses use a `local` value from outside, `resume` cannot leave that value's block. If they use none, it may be returned, stored, or sent anywhere a `once` function may go.

**[EFF-28] Paused code that is never continued (replaces the current rule).** Because `resume` is `once`, it always has exactly one owner. When that owner goes away without calling it, the paused computation is stopped and its pending `defer` expressions run.
- An owner goes away when its variable's block ends, when the variable is assigned a new value, or when the container holding it goes away.
- At the end of a block, this is ordered with the block's deferred expressions as if by a `defer` placed where the variable was declared.
- The compiler determines these points statically, so timing is the same on native and JS.
- Stopping may run cleanup that performs effects. Letting go of a `once` function whose type has effects therefore requires those effects to be allowed at that point.
- If the cleanup performs an operation whose handler saves `resume` again instead of calling it, the program panics.

**[MODE-05] Addition.** A `local` value MAY be stored in a variable or container only if the value's block lasts at least as long as that variable or container. Anything taken out of a `local` container is `local` to the same block.

**[MODE-06] Addition.** A function MAY return a value that holds its `local` arguments if its return type is marked `local`:
```ml
fn push[once T](queue: local Queue[T], item: local T) -> local Queue[T]
```
- At each call, the result may live as long as the shortest-lived `local` argument. If no argument was `local`, the result is an ordinary value. One `push` therefore serves both cases.
- A function still may not return `local` values from its own block, or keep arguments anywhere except in its result.

**[MODE-32] Containers of `once` values (new).** A type parameter accepts types containing `once` functions only if written `[once T]`. The body is then checked as if every `T` can be used only once, so it cannot copy one. Standard containers, `Option`, and `Result` SHALL be declared this way.

## What was tested in Lean

`paused-code-and-containers.patch` applies to `formal/`. It builds with no `sorry`.

| Claim | Result |
|---|---|
| No reference into a block's memory ever leaves that block | proved (`no_escape_anywhere`) |
| Paused code using nothing `local` may leave an inner block | accepted (`leaves_inner_block_ok`) |
| Paused code using a `local` value may not leave its block | rejected (`escape_rejected`) |
| A `push`-style function may return its `local` arguments | accepted (`push_typed`) |
| What it returns still may not leave the block | rejected (`push_result_cannot_escape`) |

**Not tested:** all of `[EFF-28]`, `[MODE-32]`, assignment to a variable in an outer block, and one signature serving both `local` and ordinary arguments. The model has no `defer`, `once`, assignment, or generics.

## Costs

- The compiler must insert "stop this" at every point where a `once` value can be lost, similar to Rust's drop handling. On JS this is code we generate ourselves.
- The result of a `local`-returning function is limited by *all* its `local` arguments, even ones it does not keep. This is occasionally too strict; the alternative is lifetime annotations.
- The effects rule in `[EFF-28]` also applies to ordinary `once` closures with effects, since their type looks the same. Ignoring one may need an effect you did not expect.
- `[once T]` is one more thing for library authors to learn.

## Alternative

Keep `[EFF-27]` as it is and write the scheduler in the runtime instead of in Asterion. That needs less compiler work, but reintroduces a built-in exception and rules out iterators and user-written schedulers.
