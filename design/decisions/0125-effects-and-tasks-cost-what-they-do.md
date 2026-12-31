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
| Memory for a million clauses that wait | 283 MB | 25 MB |

## A clause takes a turn only if another task can have its handler
Clauses that change a variable take turns when tasks share their handler (`[EFF-33]`). The compiler gives a `handle` a turn if its code *can* run tasks, and a row variable in a type says no more than that it can. So a parser that gets its input from a function paid for a turn at each character, two thirds of all its instructions, in a program without a single task.

- **The code looks first.** An object that tasks share has a negative count (decision 0027), and that holds for a turn as well. The clause reads this one word, and calls the runtime library only if it is negative.
- **A program without tasks has no turns.** A task gets handlers only from a function of the runtime library that has a parameter for them. If the program calls none, the simplifier takes all turns out, and the code of the clause can come to the operation.
- **A turn that nobody else wants is two atomic steps.** Before, both functions made a reference to the task that runs, only to look at it, and that is two more atomic steps each. Code that is deferred did the same.

**Why this is safe.** Other tasks can come to have the handler while one of its clauses runs: the code under the `handle` can pass its scope to an operation, and the clause starts tasks with it. But `async.scope` marks the handlers of its tasks as shared when it opens, before anybody has the scope. So the clause has seen the mark when it began. If the mark came only with the first task, the clause would run without a turn beside the others. The test `turns_during_a_clause` counts on two cores and on all. With the mark left out on purpose, 16 of 20 runs counted wrong.

| Times as long as Go | Before | Now |
|---|---|---|
| `parsing` | 8 to 13 | 0.6 |
| `lock` | 4.7 | 2.5 |

Taking a turn that is free and giving it back are one atomic step each, as with a lock in Go. But both went to the list of the tasks that run on the thread, looked for the innermost one, and noted the turn in its cell, which was three quarters of the time. Two plain words for each thread say all of that now: the number of the innermost task if it belongs to `main`, and the turn that it took last. When another task becomes the innermost one, the second word goes into the cell of the task before, and that of the new one comes from there. An operation on a handler that 100 tasks share takes 24 ns in place of 38, and Go 15.

## An object is made where it is used
`check(Triple { a, b, c }, sum)` makes a record, and the function ends early for nearly all of them. Its code comes to the call, but the record was still made first: 225 of 272 instructions for each triple.

An object that only one branch uses is made in that branch now (`passes/made/later.rs` of `asterion-mir-simplify`). Making it cannot fail, so nobody sees whether it happened. What can be seen is when the parts of an object are let go of, and whether an array changes in its place. So an object with other objects in it passes no call, nothing that changes one of its parts, and nothing of another task. An object of numbers alone passes everything. None goes into a loop.

| Times as long as Go | Before | Now |
|---|---|---|
| `triples` | 53 to 57 | 3.5 |

`triples` was thought to be about a clause that resumes several times. It is not: no clause can (`[EFF-14]`). It skips what does not fit, with an effect that never comes back, and the program in Go does the same with an `if`. That is a fair comparison for skipping, and says nothing about resuming more than once.

## What is the same in each round of a loop is made once
`board` tries each row of a chessboard, with a `handle` around each try. Each round made three objects for that handler, though nothing in them changes: the clause, the handler, and the object of handlers.

A closure, a handler, or an object of handlers that a loop would make in the same way in each round is made before the loop now (`passes/made/once.rs` of `asterion-mir-simplify`). Nothing changes such an object, and nobody can tell two of them apart. An ordinary record stays in the loop, because somebody could change it in its place, and then it would have to be copied. So does what stands in a branch, because many loops never come by it.

`board` makes 7,964 objects in place of 49,229. It took 12.3 times as long as in Go, and takes 4.2 times as long now.

**What we looked at again:** the handler of an operation that never comes back as an argument, so that no object of handlers is needed. Decision 0117 found no gain, but since decision 0120 nobody makes what nobody reads. `board` took 9.6 times as long as in Go in place of 9.8, so it stays as it is.

## Channels and tasks are looked at and not copied
`ping_pong` and `many` cost the same on one core as on ten. So the time was not in waking threads, but in the locks and atomic steps of our own path. Each takes about 5 nanoseconds, also if nobody else wants it.

- **A send or a receive that does not wait makes no reference** to the channel or to the task. Whoever calls it has both.
- **The object of a task holds the task itself,** as those of channels and locks do. `wait`, the end of a task, and its object found it in a table with a lock before. The table stays for what only has a number, such as the list of what waits.
- **A task that goes on after a receive takes its lock once** and not twice.
- **How many wait in the line of a thread is no part of the strict order** of the marks for the watcher. Only the thread itself puts something in, before its round ends or before one begins.

## Tasks are found by number in one step, and not in a tree
Each task was in two trees: that of all tasks, and that of the tasks of its scope. With 10,000 tasks, the nodes of a tree are seldom in the cache, and the two took a sixth of the time of `many`, which starts tasks that have next to nothing to do.

Both are a table now in which the number says where the value is (`registry/table.rs` of `asterion-runtime-tasks`). It has no order, and needs none: whoever lists tasks sorts them. It gives memory back when most of its tasks are gone.

**What we also looked at:** no table of all tasks at all, with a reference to the task wherever its number is kept now. That saves two more locks for each task. But cancelling, panics, and the list of what waits all go from number to number, so it would change every one of them.

## What a variable was set to is known until it changes
After `Skip.this()` in a `handle` that catches it, the program compares the stop signal with the token of that `handle`. The compiler had set the signal to this very token one line before, but knew it only where the variable was copied, and not where it was compared. So `triples` made a token and compared it in each round, though nothing stopped.

The simplifier reads what a variable was set to in place of the variable now, where it only calculates or asks. What is handed over stays as it is.

It also knows that a variable is 0 or 1 if it is never set to anything else. `row == a || row == b` gives such a variable, and the `if` after it asked whether it is 1, then whether it is 0, and had a panic for the rest.

## A variable that walks through what the caller keeps needs no counts
A loop along a list has a variable for the rest of it. A variable that gets several values owned each of them, so every step counted up for the next part and down for the last one. In `board`, which goes along such a list for each try, that was the largest part.

But if the caller keeps the list, it keeps all of it until the function ends: objects do not change, and what is in a cell is left out. Such a variable is a local without counts now (`walks.rs` of `asterion-mir-counts`). It is so only if all its values come from such a parameter or are a part of the program, and if nobody takes one of them over. For a debugger, all stays as it was.

Each such local is marked (`Holds::Kept`), and the check of MIR proves for every one of them that it is so (`rules/kept.rs`). Without the mark, the check refused right programs: an item of a list is still read after the variable went on to the rest, and it could not know that the caller keeps both.

`board` takes 1.7 times as long as in Go in place of 3.3 to 4.8, together with the step before, and `generator`, which walks through a tree, 1.2 in place of 1.85.

**What we saw besides:** `parsing` swings between 262 and 764 microseconds with nothing but the place of its loop in memory, before and after this. The processor that we measure on, a Core i9-9900K, is one of those on which a jump across a line of 32 bytes is slow. A small difference in such a loop says nothing there.

## What a loop reads and seldom keeps gets its count where it is kept
A server counted 133 times for each request, also for one that does nothing, and 54 of these were for its routes. `for route in routes` looks at each of them and keeps one. A value that is read got its count at the read as soon as some branch kept it, so every route was counted up and down in each round, on words that all threads want.

That is right outside of a loop: the array can go right after the read, and then the value has one owner and can change in its place. In a loop, the array is needed for the next round anyway. So the value is borrowed there, and gets its count where it is kept (`about.rs` of `asterion-mir-counts`).

One case stays as it was. If a call takes the value over and nobody needs the array after it, as in `for item in items { if wanted(item) { return changed(item) } }`, the count comes at the read. Otherwise the array and the function would both have the item, and it would be copied to change it.

## Handlers from further out need no count
16 of the 133 counts of a request were for one object: the handlers around the server, which all requests on all threads have. There were two reasons.

**A function that makes an object of handlers for another one.** If a function calls one that needs a further handler, it puts the handlers that it got itself into a new object, with the new one. That object counted them. But they live longer than all code that has them, as decision 0117 says for handlers that are arguments. So they are borrowed there too, if the new object goes only to calls and into other such objects. If it goes anywhere else, everything in it has its counts as before.

The check of MIR has a rule for it: what is borrowed comes from a parameter that the function does not take over, and an object that has it is never given back, kept, or changed.

**A task.** Each task had a reference to the handlers of its scope. The scope has them until its last task has ended, and lets go of them after that. So a task borrows them. Nothing can start a task in a scope that has ended: a scope is `local`, so no task outside can have it, not even through a channel.

Together with the loops, a request of a server with five routes changes shared counts 81 times and not 133. On objects that all threads want, it was 70 times and is 38, of which the handlers have none.

## A map lends what it gives
`map.get(key)` gave a new reference to the value, and the code that had it let go of it afterwards. For data that all threads read, these were two changes of a shared count for each read, a third of its time. An element of an array never had them, because it is a part of the array for as long as the array is there.

The same is true of a value and of a key in a map. So the runtime library gives them without a reference, as it does with handlers, and the counts add one where the value outlives its place: if the map goes, if the map changes, or if somebody keeps the value. Taking a value out of its place for `map.update` is such a change, also if the map itself stays.
