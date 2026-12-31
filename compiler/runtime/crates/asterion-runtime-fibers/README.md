# `asterion-runtime-fibers`

Stacks of their own for the runtime library of the native target (decisions 0029 and 0030). It
uses `asterion-abi`, `asterion-runtime-objects`, `corosensei`, and `libc`.

## What is in it

- **`fibers.rs`.** A fiber is a stack of `corosensei` for the code of a `handle` whose clauses go on
  after `resume`, and for each task. An operation of such a `handle` puts its fiber aside and runs
  the clause on the stack of the `handle`; an operation of a `handle` further out is passed from
  fiber to fiber until it reaches its own; a task that waits puts its fibers aside until its
  scheduler goes on with it, on any thread. A thread notes the fibers that run on it, the innermost
  last (`current`, `depth`, `is_running`).
- **`fiber_stack.rs`.** The memory of a fiber: 8 MB of address space, of which only the used pages
  take memory, with a guard page at its low end. Freed stacks are kept for the next
  fibers, and what a deep one used below its first 64 KB goes back to the system. If the system gives no
  stack, it says whether the number of mappings is the reason.
- **`stack.rs`.** The handler of `SIGSEGV` on a stack of its own, which tells a touch of the guard
  area of the stack of the program, or of the fiber that runs on the thread (`enter_fiber`,
  `leave_fiber`), from other faults and turns it into a panic (EXP-48). Each thread that runs code
  of the program needs `guard_this_thread` or `guard_fibers_of_this_thread`.
- **`readable.rs`.** Reads a word that may not be there: the handler of `SIGSEGV` goes on after such
  a fault. `SIGPROF`, whose handler reads such words too, waits until that handler has ended.
- **`asleep.rs`.** Where a fiber that waits stopped, and since when, for the list of what every task
  does (PRG-55), and for a debugger that goes to a task (PRG-76).
- **`threads.rs`.** The threads that run the program, and what they do now, asked with `SIGPROF`:
  for the calls of a task that runs, and, by a timer of each thread, for the samples of a profile
  (PRG-56). `ring.rs` is the room for the samples of a thread.
- **`frames.rs`.** The calls that have not ended, found through the frame pointers on the stack: for a
  panic (MODE-42), and for a list of what every task does.
- **`interrupted.rs`.** Where a signal interrupted a thread, and from which call of the program a walk
  through the calls goes on there: in the runtime library, the one that its entry noted
  (`entries.rs` of `asterion-runtime-objects`).
- **`calls.rs`.** `calls::call` is the only way into compiled code from the runtime library: the code
  of a closure, with its handlers and up to eight arguments.

## What callers rely on

- A panic inside a fiber goes through `upward::panic` of `asterion-runtime-objects`, so the start
  program must have installed it; `catch_panic`, in `asterion-runtime-panics`, leaves a fiber that
  panicked.
- The functions that read what a thread notes are never inlined, because the code of a task can go
  on on another thread after it waited.
- Code that lets the program run, by calling it or by switching to the stack of a fiber, does so in
  `entries::keeping`, so that its own call is noted again after that.

## Tests

From `compiler/runtime`: `cargo test -p asterion-runtime-fibers --target x86_64-unknown-linux-musl`.
Fibers themselves are tested through compiled programs: the native conformance tests of
`asterion-cli`, such as the files of EXP-48, EFF-12, and MOD-30.
