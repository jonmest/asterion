# 0130 — Ask Before the Work Whether It Is Needed

**Date:** 2026-12-31

**Status:** Decided, and built.

## Context
Reading 4 KiB of a file that the system has in memory anyway took nine calls of the system and 160 atomic steps, and a thread was woken for it. We looked for the reason at every place where a program reads, writes, asks a database, or answers a request, and it was the same one each time: **the runtime library did work before it asked whether anybody needs it.**

- It prepared everything for a wait, and then the bytes were there already.
- It made 64 KiB of zeros for a read, and then nothing came, or 16 bytes.
- It copied the address of the other side for the text of an error, and then there was no error.
- It put what is open into a table for the whole program, and the object of the program that stands for it had room for it.
- It kept a place for the body of a request that had none.
- It joined those who wait for the end of a connection at each read, and the connection hardly ever ends.

Each of these is cheap alone. Together they were most of what a small operation costs, and those that touch a lock for the whole program get worse with every core.

## Choice
**The question comes first, and the work only after the answer.** That is the rule for all code of the runtime library, and these are its forms.

**A wait begins with a look.** `reactor::wait` asks first whether the task was cancelled, then whether the result is there, and only then puts the task aside. A result that is there costs no lock and no object. A task that was cancelled before stops before it takes anything, and one that is cancelled after bytes came leaves them for the next reader, as before. The task looks itself for the first time, on its own thread, and only the next look comes from outside.

**The system is asked whether it has a part of a file in memory.** `preadv2` with `RWF_NOWAIT` gives the bytes if they are there and says so if not, and never waits for a disk. Only then does a thread read that may wait. If a file system does not know the question, as `tmpfs` of older kernels, it is asked once for each file and not at each part. A task that always finds its data would hold up the others on its thread for ever, so it takes turns with them as with any other work, and waits for its next turn on its own thread: a task beside an endless reader slept for 1 ms and was back after at most 2.3.

**What is open is in the object that stands for it.** Files, connections, listeners, folders that are watched, databases, processes, requests, and calls of gRPC had a table for each kind with one lock. Channels and locks of `std/async` never did that, and now nothing else does where an object of the program stands for it. What is closed is taken out of the object. So use after `close` says the same as before, also in another task, and work that has begun goes on with what it has. What has to be found without an object stays in a list: servers, for the end of the program, and databases, for whoever asks how much of them is used.

**A request without a body makes nothing for one.** A server notes only those requests by number whose answer has no end of its own, as events.

**A read gets its memory when the bytes are there.** It is 4 KiB, and more after a read that filled it, up to 64 KiB. Nobody writes zeros into it first. A connection that waits has none, so 10,000 of them that rest hold no buffer.

**A text for an error is made when there is an error,** from what the object of the program says anyway. What a library in C only reads is lent to it.

**An end that has not come costs one look.** `Stopper` is a mark and a list of those who wait. Nobody joins the list who does not have to wait.

**What a connection waits with is there once.** An `async` function or block that takes a piece of work and waits for it holds it twice: as it got it, and as it runs it. A connection had several of these around each other, so it took 37 KB for what needs 10, for as long as it was open. The work gets one place in memory now, and what stands around it holds only its address.

**A thread keeps four stacks of tasks for itself,** and only the rest goes to the list of all threads.

**The compiler does the same.** It copied the text of all files for the rare case that a program needs a module that its part of the library does not have. Now it looks at the imports, which depend on nothing but the text, before it chooses the part. Each file is parsed once and its text is moved.

## What we did not do
**Reading files with `io_uring`.** It would make many reads at once cheaper, but one read with the data in memory is one call now, and cannot be less. Containers often forbid it.

**Keeping a file in memory (`mmap`).** The file can change or shrink meanwhile, and then the program dies.

**A table with many locks instead of none.** It hides the lock and keeps the lookup, the number, and the object for each entry.

**No limit for how long a reader of memory goes on.** It is tempting, as each turn costs a little. But a program that reads a large file would then hold up a server on the same thread.

## Numbers
| Operation | Calls before | Now | Atomic steps before | Now | Blocks of the runtime library before | Now |
|---|---|---|---|---|---|---|
| 4 KiB of a file | 8.6 | 1.2 | 161 | 8 | 9 | 0 |
| 4 KiB of a file at a place | 8.1 | 1.1 | 122 | 8 | 8 | 1 |
| A line of a file | 0 | 0 | 6 | 6 | 1 | 0 |
| A write into a file | 7.2 | 7.0 | 168 | 162 | 10 | 7 |
| TCP, two writes and two reads | 6 | 6 | 414 | 293 | 28 | 18 |
| A query of SQLite | 6.5 | 6.1 | 257 | 250 | 62 | 43 |
| A query of Postgres | 3 | 3 | 251 | 247 | 53 | 44 |
| A request, HTTP/1.1 | 3 | 3 | 493 | 478 | 28 | 23 |
| A request with a body | 3 | 3 | 589 | 549 | 38 | 34 |
| A request, HTTP/2 | 3 | 3 | 666 | 658 | 32 | 29 |
| A task that is started and waited for | 0 | 0 | 115 | 108 | 6 | 6 |

The memory that the runtime library takes for a short request went from 10.9 KB to 2.7, and that for a round of TCP from 130 KB, for 16 bytes in each direction, to 2.5.

**What is left of a query.** We counted who asks for memory. For SQLite, half of the 40 blocks are the query itself: 9 for its text and its values, 8 for the names of the columns, the rows, and their values, 3 for the objects that the program gets, and 2 for the text by which SQLite finds the statement again. The other half is the way to another thread and back, as SQLite waits for its file inside of the call: 5 for the wait of the task, and the rest for the connection that it takes, the work that it sends, and the answer. The way there is also nearly all of the six calls. Four blocks were the first word of the statement in small letters, only to compare it, and are gone since. For Postgres, the way is shorter, and the answer is longer: 5 blocks for the messages and 7 for the names and types of the columns, which come with every answer.

**What is left of a request.** A quarter of the atomic steps is for the routes and handlers of the program, which all tasks share. Then come the task of the request and the wait for the next one. The rest is hyper and Tokio.

The atomic steps are those of the runtime library and of what it is built from, without the memory allocator, counted with `callgrind` on two threads. The calls come from `strace`.

## The budget
A test counts what each of these operations needs and fails if one needs more (`counts/calls.rs` of the tests of `asterion-cli`): calls of the system, objects of the program, blocks of memory that the runtime library takes for itself, and the bytes of both. `ASTERION_CHECK_OBJECTS=1` says the last ones at the end of a program. Copied bytes nearly always end in a new object or a new block, so the bytes also say what is copied. One operation is a request that waits for a query, as those of real services do. No test looks at a clock.

| Operation | Calls | Objects | Blocks | Bytes of both |
|---|---|---|---|---|
| A request | 3.5 | 86 | 24 | 7,200 |
| A request on a connection of its own | 20 | 86 | 51 | 28,500 |
| A request with a body | 4 | 107 | 36 | 18,500 |
| A request that waits for a query of SQLite | 16 | 125 | 58 | 12,500 |
| A request with HTTP/2 and encryption | 3.5 | 95 | 32 | 9,500 |
| 1 KiB of a file | 1.5 | 2 | 0.1 | 8,350 |
| 1 KiB of a file at a place | 1.5 | 2 | 1.1 | 9,400 |
| A line of a file | 0.05 | 3 | 0.1 | 140 |
| A write into a file | 10 | 1 | 6.5 | 1,360 |
| TCP, two writes and two reads | 6.5 | 10 | 17.5 | 2,400 |
| A query of SQLite | 12 | 35 | 34 | 4,900 |
| A query of Postgres | 8 | 41 | 40 | 7,500 |
| A value through a channel and back | 0.1 | 2 | 0.1 | 75 |
| A lock that nobody has | 0.05 | 3 | 0.1 | 185 |
| A task that is started and waited for | 0.1 | 2 | 4.5 | 720 |

An array of bytes takes 8 bytes for each byte today, which is nearly all of what a part of a file takes. The budget goes down with that.
