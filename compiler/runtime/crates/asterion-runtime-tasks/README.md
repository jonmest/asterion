# `asterion-runtime-tasks`

Tasks of the runtime library of the native target: schedulers, scopes, channels, publishers, locks,
turns, and the one way in which work outside of the program waits for a task (decisions 0029 and
0030). It uses `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`,
`asterion-runtime-fibers`, `asterion-runtime-panics`, and `tokio`. It has no `unsafe` code, and
`lib.rs` says so with `#![forbid(unsafe_code)]`.

## What is in it

- **`world.rs`.** The table of everything that the tasks use, under numbers and under one lock,
  so that what the program sees does not depend on addresses. The lock is never held while code of
  the program runs; what has to happen after it is let go of waits in `After`.
- **`running.rs`.** The tasks that run on this thread, from the innermost out, and the scheduler
  and handlers that an operation of `Async` reaches (`target_of`).
- **`natives.rs`.** The values of the runtime library that tasks own, as objects of the kind
  `Native` that hold their number. `freed` lets go of what such an object held; the start program
  installs it as an upward call of `asterion-runtime-objects`.
- **`cells.rs`.** The part of a task that changes while it runs and waits, under a lock of its own.
- **`scheduler/`.** `run.rs`: a simulation runs its tasks one after the other on the stack that
  started it, in a fixed order; a scheduler of `main` hands every task that becomes ready to the
  threads of Tokio (`threads.rs`). `timers.rs`: the timers, in the order in which they are due.
- **`scopes/`.** Scopes (`scope.rs`), tasks in the table (`task.rs`), and cancelling either
  (`cancel.rs`).
- **`shared/`.** What tasks share: channels, publishers, locks, and the turns of a `handle` whose
  clauses tasks run at the same time.
- **`waiting/`.** Waking tasks (`waking.rs`), the lines of what tasks wait for and the message when
  every task of a simulation waits (`lines.rs`), and work outside of the program (`outside.rs`).
- **`stopping.rs`.** Whether the system asked the program to stop, and the stop signal that then
  passes through the rest of `main`. The thread that waits for the signals of the system is part of
  the start program; it only calls `ask` and `stop_main`.
- **`exports.rs`.** The functions of `Async`, `defer`, and turns that compiled code calls, through
  the table of the start program.

## What callers rely on

- **The lock order.** Locks are taken in one order: the table, then a channel, then a task. No code
  takes another lock while it holds the lock of a task. A send, a receive, and the wake of the task
  at the other end only take the lock of the channel and that of the task.
- **Values that cross to another task are shared.** A task of `main` that hands a value to another
  task marks what it reaches as shared, so that its counts change atomically from then on (the
  scheme of Lean 4, decision 0027).
- **The park interface.** Work outside of the program, such as input and output on the threads of
  Tokio, waits for a task with `park`: it starts the work with a `Deliver`, which may be called on
  any thread and makes the task ready at once, and gives back an `Abort`, which stops the work if
  the task is cancelled first. `in_task` says whether a task runs at all; outside of tasks the
  thread waits for the work itself. `tokio` gives the runtime of Tokio that the threads of `main`
  use.
- **Caught panics.** `defers_now` and `restore_defers` let the export of `catch_panic` put back how
  much deferred code a task runs after a caught panic, which leaves that code without saying so.

## Tests

The tasks are tested through programs: from `compiler/`, the native tests of `asterion-cli`
(`cargo nextest run -p asterion-cli native_ every_native caught parallel`), with
`ASTERION_CHECK_OBJECTS=2` to check that every object is freed.
