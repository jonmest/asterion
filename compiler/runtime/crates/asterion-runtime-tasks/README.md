# `asterion-runtime-tasks`

Tasks of the runtime library of the native target: schedulers, scopes, channels, publishers, locks,
turns, and the one way in which work outside of the program waits for a task (decisions 0029 and
0030). It uses `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`,
`asterion-runtime-fibers`, `asterion-runtime-panics`, and `tokio`. It has no `unsafe` code, and
`lib.rs` says so with `#![forbid(unsafe_code)]`.

## What is in it

- **`world.rs`.** The table of what tasks share beyond themselves and their scopes, under numbers
  and under one lock, so that what the program sees does not depend on addresses: schedulers,
  timers, locks, channels, publishers, and turns. The lock is never held while code of the program
  runs; what has to happen after it is let go of waits in `After`.
- **`registry.rs`.** Tasks and scopes by their numbers, in 64 parts with a lock each, and the
  numbers themselves, so that starting and ending a task does not lock the table.
- **`running.rs`.** The tasks that run on this thread, from the innermost out, and the scheduler
  and handlers that an operation of `Async` reaches (`target_of`).
- **`natives.rs`.** The values of the runtime library that tasks own, as objects of the kind
  `Native` that hold their number. `freed` lets go of what such an object held; the start program
  installs it as an upward call of `asterion-runtime-objects`.
- **`cells.rs`.** A task: what it is, and what changes while it runs and waits under a lock of its
  own. What the tasks of a scheduler count together without the table (`Counts`).
- **`scheduler/`.** `run.rs`: a simulation runs its tasks one after the other on the stack that
  started it, in a fixed order; a scheduler of `main` puts every task that becomes ready into the
  line of the thread on which that happened (`queues.rs`). Tokio runs the rounds in which a thread works
  through its line (`rounds.rs`), and one thread watches the others and hands on what waits behind a long
  task (`watcher.rs`). When as many tasks calculate as there are threads, it calls one that rested
  (`spares.rs`). `work.rs` runs futures of the runtime library, such as connections, in the same lines:
  whoever starts one uses `begin` or `begin_for`. `threads.rs` starts the threads and runs a task.
  `timers.rs`: the timers, in the order in which they are due.
- **`scopes/`.** Scopes (`scope.rs`), whose tasks are in 8 parts with a lock each and a count;
  starting and ending tasks (`task.rs`); cancelling either (`cancel.rs`);
  ending the scopes around a task that a panic left (`panicked.rs`); and the time that is left of an
  `async.timeout`, or its end before that, for the clients of other servers (`limits.rs`).
- **`shared/`.** What tasks share: channels, publishers, locks, and the turns of a `handle` whose
  clauses tasks run at the same time.
- **`waiting/`.** Waking tasks (`waking.rs`), the lines of what tasks wait for and the message when
  every task of a simulation waits (`lines.rs`), work outside of the program (`outside.rs`), and what
  every task does now, for a person who asks (`seen.rs`) and for a debugger (`debugger.rs`, PRG-76).
- **`stopping.rs`.** Whether the program was asked to stop (`ask`), by the system or because its
  output is lost, and the stop signal that then passes through `main`. Inside of a scope, the first
  task is cancelled. Outside of every scope, `main` gets its stop signal where it waits and at its
  next operation that waits or writes (`stop_main_here`, `main_must_stop`, `after_writing`), unless
  it runs deferred code. The start program has the thread that waits for the signals of the system,
  and ends a program that only calculates (`calculates`).
- **`exports.rs`.** The functions of `Async` that compiled code calls, through
  the table of the start program.

## What callers rely on

- **The lock order.** Locks are taken in one order: the table, then a part or the rest of a scope,
  then a channel or a `Lock`, then a task. No code takes another lock while it holds the lock of a task. A part
  of `registry` is locked only to find, add, or take away an entry, so it can be locked under any
  other lock. Starting a task of `main` takes the part of its scope and of `registry`; running it
  takes only its own lock; its end takes the same as its start when it ends with a value that no
  task waits for and it is not the body of its scope, and the table otherwise, or when it is the
  last task of its scope. A send, a receive, the wake of the task at the other end, and waiting for
  input or output only take the lock of the channel or the work, and that of the task. Taking and freeing a
  place of a `Lock` takes only what guards that one, and the lock of a task that waits for it.
- **Waiting for a task.** `task.wait` notes the waiter under the lock of the task that it waits
  for, and with the table locked; a task with waiters ends with the table locked. So a task either
  ends before the waiter looks, or finds the waiter. A task that `task.cancel` stopped notes that
  (`Cell::stop`), and a wait for it is a panic, because nothing stops the waiter.
- **Every task waits.** The tasks of a scheduler of `main` count in `Counts::busy` from when they
  are woken until they wait, and a wait for input or output counts until the task goes on. When it
  reaches 0 and no timer is set, nothing can wake a task: the timers change only under the table,
  where this is looked at.
- **Values that cross to another task are shared.** A task of `main` that hands a value to another
  task marks what it reaches as shared, so that its counts change atomically from then on (the
  scheme of Lean 4, decision 0027).
- **The park interface.** Work outside of the program, such as input and output on the threads of
  Tokio, waits for a task with `park`: it says which kind of `Work` it is and starts it with a `Deliver`, which may be called on
  any thread and makes the task ready at once, and gives back an `Abort`, which stops the work if
  the task is cancelled first. `asker` comes before that, and before the work takes anything: it says whether a task
  asks, and whether it has to stop, and makes nothing. Outside of tasks the thread waits for the work itself, until `main_must_stop`. `tokio` gives the runtime of Tokio that
  the threads of `main` use.
- **Caught panics.** `defers_now` and `restore_defers` let the export of `catch_panic` put back how
  much deferred code a task runs after a caught panic, which leaves that code without saying so.

## Tests

The tasks are tested through programs: from `compiler/`, the native tests of `asterion-cli`
(`cargo nextest run -p asterion-cli native_ every_native caught parallel`; `parallel` runs programs
whose tasks start, end, wait, fail, and are cancelled at the same time on all cores), with
`ASTERION_CHECK_OBJECTS=2` to check that every object is freed.
