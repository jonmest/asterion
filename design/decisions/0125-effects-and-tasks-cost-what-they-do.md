# 0125 — Effects and Tasks Cost What They Do

**Date:** 2026-12-31

**Status:** decided. It goes on from decisions 0114, 0117, and 0120. The first part is built.

## Context
A clause that ends with `resume` is a call since decision 0117. Other clauses, and what tasks share, still cost many times as much as the work that they do.

## What a clause has left to do after `resume` waits in a list
A clause can do something after `resume`, with the result of all code that comes after the operation:

```ml
handle steps(count, last) {
  Operator.step(number) => {
    let later = resume(())
    (number * 503 + later * 37) % 1009
  }
}
```

The code of such a `handle` had a stack of its own. Each operation left that stack, ran the clause on the other one, and came back. That took 835 instructions and three objects.

**A clause is two functions now.** The first one is its code up to `resume`. It runs where the operation happens, as every other clause does, puts the second one into a list of the `handle`, and gives the operation its answer. Once the code of the `handle` ended, the runtime library calls what is in the list, the last one first. Each gets what the one before it gave: a value, or the stop signal that leaves the `handle`, for which it only runs its deferred code.

This is allowed because `resume` is called at most once, in no loop, and is no value (`[EFF-14]`). So nothing can go on with the code twice or later, and nobody needs its stack to be kept.

JavaScript has kept its clauses in such a list from the start. So the order of all that happens is the same as before on both targets.

- **What goes along.** The lowering makes the whole clause first and then takes it apart (`handle/rest.rs`). Two numbers go along as they are. All else that the second function reads is in a closure.
- **What still has a stack.** If `resume` is inside of another `handle` in the clause, or of a call whose failure is caught, a stop signal can still end that one. Its token is a place on the stack of the clause, which would be gone. A program for a debugger keeps the stack as well, because a debugger shows the variables of a function.
- **Tasks.** A task cannot use such a handler (`[EFF-58]`). If the compiler ever misses one, the list notices that it is used from elsewhere, and the program panics as before.

**At most 5 million clauses of one `handle` can wait.** Each took a part of the stack before, so an endless loop ended with `the program ran out of stack`. A list would grow until the machine has no memory left. The limit is what the main stack had room for; a task ended after 30,000 to 50,000. Both targets have the same limit and the same message. At the limit, a list of clauses that keep numbers has 120 MB.

| One step of `after_resume` | Before | Now |
|---|---|---|
| Instructions | 835 | 150 |
| Objects | 3 | 0 |
| Times as long as Go | 29 | 3.4 |
| Memory for a million clauses that wait | 319 MB | 25 MB |
