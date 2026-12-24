# 0045 — Looking Into a Running Program

**Date:** 2026-12-22

**Status:** Accepted. In `std/observe/inspect`, `processor` is `cpu_profile`, `memory` is `memory_profile`, and `numbers` is `usage` (decision 0084).

## Context
A service that runs says what it did (`0039`), but not what it does now. When it hangs, or uses the whole processor, or its memory grows, nobody could see why without stopping it: a debugger finds no names in a program that `asterion build` made (`0060`). Go and Java answer these questions with a signal and with profiles, and people know their tools.

## Choice
- **One module, `std/inspect`, with a system effect of its own**, `Inspect` (`[PRG-55]` to `[PRG-57]`). The row of a function then says that it can see the insides of the program, and a test handles it. As a part of another effect, every handler of that effect would miss clauses.
- **The library opens no route.** The program answers with the text or the file where it wants, and closes the route itself. The rule says that it has to.
- **`SIGQUIT` for the tasks, without a word in the program**: a service that hangs is often one that nobody prepared for it. The thread that already waits for Ctrl-C waits for this one as well.
- **Tasks that do the same are written once.** A service has thousands of them, and what differs is what helps.
- **What a task waits for costs a few words when it waits**: the address of its last call and a time from the clock of the system that costs the least. The calls themselves are read only when somebody asks, while the lock of the task keeps it from going on.
- **A timer of its own for each thread**, with `SIGPROF`, a hundred times for each second that the thread uses the processor. One timer for the whole process sends at most one signal for each tick of the system, so it counts too little on many cores; Go changed for the same reason.
- **The signal handler takes no memory and no lock.** It writes into room that its thread got before. It walks through frame pointers, as a panic does, and reads each word with two instructions of our own, so that the handler of `SIGSEGV` knows a fault there and goes on. That handler keeps the signal of a profile away while it runs: a second fault inside of it would end the program.
- **Each call into the runtime library is noted.** The library of Rust and that of C use the register of the frame pointer for something else, and a third of the lists had no line of the program for a task that was in them, such as in `Clock.now()`. So the table of the runtime functions holds an *entry* for each: a few instructions that note the frame pointer of the program and the address after the call in two words of the thread, and jump to the function. The macro that makes the table makes them, so a new function cannot be without one. The signal handler starts its walk there, unless the program itself was interrupted. If nothing is noted, it lists nothing, because a walk from any other number could name calls that ended long ago. What calls the program or switches to another fiber puts the note back afterwards.
- **Samples of the memory, always taken in a program that can ask for them**, one for about each 512 KiB, as Go does. A sampled object gets its memory from `malloc` and not from a slab, so freeing any other object costs nothing more. A program that cannot ask takes none.
- **One table with the places of all code, in every program.** A signal can come between two calls, so a table of the calls alone is not enough. This one is for panics, tasks, and profiles, and took the place of the table of the calls.
- **The names of the standard library and of new objects are in the program only if it can make a profile.** The compiler sees whether it reaches `processor` or `memory`. A new object then has a place of its own in the table, named `new` and its type, so the profile of the memory has types without a word in each object.
- **The format of pprof, written by ourselves**, about 150 lines: numbers and lengths. `flate2`, which the runtime library has for `gzip` already, packs it.
- **One new crate**, `asterion-runtime-inspect`, above tasks and input and output. What the signal handler and the walk need is in `asterion-runtime-fibers`, and the samples are in `asterion-runtime-objects`.
- **A mark in each start program.** It has a number made from the list of the functions of the runtime library and the form of the image. `asterion build` looks for it and refuses a start program with another one, for each machine. Before, only their count was compared, and only when the built program started.

## Costs
- No package is new. `asterion-start-plain` grows by 139,392 bytes, from 2,147,824 to 2,287,216, and the other two by about the same.
- One effect with four operations, one function, and one signal that no longer ends a program.
- Each wait of a task writes five words more and reads a clock.
- Each call of a runtime function runs three instructions and a jump more: making and freeing 20 million objects, sorting 2 million numbers, and writing 5 million numbers as text each took at most 2% longer, with the best of 21 rounds compared. The start program is 8,272 bytes larger.
- The table of all code has 1,315 bytes for `examples/web_server` instead of 615 for the calls alone, and 9,110 instead of 4,002 for `examples/orders_database`, whose code has 2 MB. That is less than 0.5% of each image. The code itself is the same.

## What we did not choose
- **A command `asterion inspect` that connects to a program.** It needs a port or a socket that every program opens, and somebody to protect it.
- **Names for the functions of the runtime library.** The start programs are stripped, and the table of their names would be larger than most programs. The function of the program or the library that called them is there.
- **A profile of what tasks wait for**, as the block profile of Go. The list of the tasks answers the same question for one moment.
- **The calls of every object.** Each would have to keep them.
- **A note only in the functions that go into the code of others**, such as time, random bytes, and numbers as text. Somebody would forget it for the next one, and a task that waits could leave it on the wrong thread.
- **A search through the stack for addresses of the program.** It finds calls that have ended.

## Reconsider if
- `the runtime library` is a large part of the profile of a real service. Then the exported functions need names.
- A person needs to see a program that has no route and no terminal, such as one in a container without a shell. `kill` from outside of the container works already.
