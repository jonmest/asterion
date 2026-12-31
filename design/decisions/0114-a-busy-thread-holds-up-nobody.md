# 0114 — A Busy Thread Holds Up Nobody

**Date:** 2026-12-30

**Status:** Decided, and built.

## Context
A service on two cores answered short requests while a long one, which calculated for 46 ms, came ten times in a second. The slowest hundredth of the short ones took 38 ms, although the second thread had time for them. With the long work in a program of its own on the same two cores, it took 4 ms.

Tasks run on the threads of Tokio. Tokio keeps the piece of work that a thread began or woke last in a place of its own, and that thread runs it next. No other thread can take it from there. Most work gets faster by that, because what it needs is still in the cache of that core. But it relies on the work before it being short, and a task of a program can calculate for as long as it likes:

1. The task that takes requests starts a task for one, and then waits for the next request. That wait is a piece of work of Tokio, and lies in the place of the thread.
2. The thread then ran the new task directly, from a place of our own beside that of Tokio.
3. The new task calculated, and until it was done, nobody waited for requests.

The same could happen to the piece of work that hands on what a busy thread keeps back, and to the second task that a task starts while all threads are busy. Then a task waited for the end of another one, for however long that took.

The same places cost time when nobody calculates. A task that became ready went to another thread whenever one was free. Waking a thread takes 4 to 5 microseconds, more than most requests need for their own work.

## Choice
**Each thread has a line of its own, and what becomes ready on a thread goes into its line. Nobody is woken for that.** What was woken last runs first, because what it needs is still in the cache, but at most eight times in a row while others wait. Tasks that start run in the order in which they were started, as in a simulation. A thread that has nothing left takes from the line for all, and then half of the line of another thread.

**One thread is woken for a burst.** If more than one piece of work is ready when a thread begins a round, as when several connections had something to read at once, it wakes one free thread, which takes half. That one wakes another if more is left. What comes during a round is mostly the next step of what runs, and wakes nobody. Without this, a service with 16 connections had a thread that rested while there was work, and answered a tenth fewer requests than before.

**One thread watches all others.** It pauses for 50 microseconds between two looks at first, and Linux adds about as much. If a thread is still at the same task as at the last look, what waits in its line goes to the line for all, and one free thread is woken. That thread also waits for connections and timers from then on, which nobody else may be doing. While no long task holds up others, the pauses grow to a millisecond. That somebody waits in the line of a thread that works through it does not count: that is always so under load. When there was nothing to do for a while, it sleeps.

**Spare threads come when as many tasks calculate as there are threads.** There are as many of them as of the others, but at least 2 and at most 8. They rest inside of Tokio, look for no work, and wait for no connections. If all other threads have been at the same task for 10 milliseconds, the watcher calls one. Linux shares the cores between it and the others, so short tasks go on beside the long ones. It goes to rest again when it was not needed for 100 milliseconds. A short request beside two endless calculations on two threads took about 440 ms before, and takes half a millisecond now; Go needs 10 ms. Resting spares cost about 0.04 ms each at the start of a program with tasks, and no processor time for a request that could be measured. In five seconds of full load, none was called without need.

A thread that waits in a call of the system, such as for a slow disk, counts as held up as well. That is right: the others wait behind it in the same way, and it uses no core meanwhile, so the spare one takes nothing away.

**All work of the runtime library that waits goes into the same lines,** and not only tasks: connections, the clients of databases, gRPC. `begin` and `begin_for` start it. If Tokio started it, a task that wakes a connection would put it into the place from which no other thread can take it, and it would wait until that task has calculated. That was so before: a part of an answer that was sent before a long calculation arrived after it. The type that the rest of the runtime library gets of Tokio has no `spawn`, and a pattern of `just quick` refuses the other ways. So new code cannot go past the lines by mistake.

**Tokio stays below.** It waits for connections and timers, and runs the rounds in which a thread works through its line. A round ends after 32 turns, if it lasted for a tenth of a millisecond by then, so that connections and timers get theirs. It ended after 32 turns in any case at first. Many turns take less than a microsecond, and after each round Tokio looks for other work and wakes a thread for that.

**The turn of a handler is free when a clause gives it back,** and one task that waits for it is woken to ask again. Before, the turn went to that task directly. As soon as one task waited, each clause ended with a change of tasks, which takes many times as long as most clauses: with 100 tasks that share a handler on 16 threads, an operation took 1.2 microseconds, and takes 0.1 now. A task that finds the turn taken looks again for about a microsecond before it waits, because a clause never waits while it has the turn. A task that has waited for a millisecond gets the turn directly, at most one in each millisecond. A task that was woken and found the turn taken goes to the front of the line again. **So the one that waits longest gets the turn at most a millisecond after it came to the front, once the clause that runs then gives it back, and one with ten others before it after about eleven.** To that comes the time until a thread runs it, as for every task. No rule promises an order here. A `Lock` promises one, so its places still go directly to the task that came first.

**Each `Lock` has a lock of its own,** as channels have. All of them were in one table for the whole program, so tasks with a lock each waited for each other: with 16 of them on 16 threads, a run took 0.4 to 0.5 microseconds, and takes 0.12 to 0.15 now.

**A stack that is kept gives back what lies below its first 64 KB, if its task went that deep.** Up to 256 stacks are kept for the next tasks, and each kept the memory of the deepest call that it ever had. After 256 tasks with 100,000 calls inside of each other, a program had 394 MB for as long as it ran, and has 21 MB now. A few words at that depth show whether a task came there, so shallow tasks pay nothing that could be measured. One that goes 1.6 MB deep takes about an eighth longer, because the system gives it fresh memory each time. We looked at leaving some deep stacks as they are, for programs that go deep in every request, and did not do it: that would be another limit to choose, for a small gain.

**A program that cannot have more tasks says so.** Each stack takes two mappings of memory, and Linux gives a program 65,530 where nobody changed `vm.max_map_count`, which a container takes from its machine. So about 32,000 tasks can run or wait at the same time. The message was `the program ran out of memory`, with which nobody finds the reason. It names the limit now. More tasks than that would need guard pages without a mapping of their own, which Linux has only since version 6.13.

**A connection sets the time limit for the head of a request only if the head does not come whole.** It was set for each request and taken away at once, and because it was due before all other timers, it woke the thread that waits for them.

| Calls to wake a thread for each request | Before | Now | Go |
|---|---|---|---|
| 1 connection | 2.0, and 1.6 for the wait of Tokio | 0 | 1.2 to 1.3 |
| 16 connections | 0.31, and 0.21 | 0.05, and 0.01 | 0.21 |
| 64 connections | 0.20, and 0.10 | 0.05, and 0.01 | 0.15 |

With one connection, a request is now three calls of the system in all: one read, one write, and one wait.

**How this was counted.** `strace` stopped the program only at the calls that wake or wait (`--seccomp-bpf`). An earlier count, 2.9 for each request with 64 connections, came from `strace` stopping it at every call. That makes each call take many times as long, so threads run out of work and sleep that would not have slept, and then have to be woken. A count with many connections is only worth something if counting does not slow the program down.

## A budget for calls of the system
A call of the system takes about as long as 280 calls of a function, and one that wakes a thread ten times that. They creep in unseen, because each one alone is fast. So a test counts them for the operations of every day (`counts/calls.rs` of the tests of `asterion-cli`), and never looks at a clock.

| Operation | Before | Now | Allowed |
|---|---|---|---|
| A request on an open connection | 11.3 | 3.0 | 3.5 |
| A value to another task and one back | 0 to 2.6 | 0 to 0.03 | 0.1 |
| Starting a task and waiting for it | 0.04 to 3.0 | 0.01 to 0.03 | 0.1 |
| A lock that nobody has | 0 | 0 | 0.05 |

The numbers before differed from run to run for the two operations with tasks, from hardly any call to one or more at each step. So with the old runtime the test for requests fails each time, and the others only now and then. They are there so that waking does not become the rule again. What is allowed is more than what is needed, because on a busy machine the watcher takes a thread for held up that only waits for its core. Only one operation runs at a time, so counting does not change what happens. `strace` counts, and without it the test passes and says so.

## What we did not choose
**A smaller repair alone.** The first one gave a kept task to Tokio, so that it takes the place and what was there moves to the queue. That ended the worst case and stays true as a rule, but each task still woke a thread.

**The switch of Tokio that turns the place off,** `disable_lifo_slot`. It is one line and gives the same times, and the programs of `benchmarks/tasks` were up to a tenth faster with it. But it is only there if everything is compiled with `--cfg tokio_unstable`. Tokio may then change or remove it in any version, also in one that only repairs something, so each update would have to be read for it. The flag belongs in every way in which we build the runtime library, for each machine, for Kafka, for tests, and for a release, and one that is forgotten does not compile. It turns on parts of Tokio that we do not use, and a program is 220 KB larger. Above all, without the place everything that Tokio itself runs next also wakes a thread.

**A newer Tokio.** Version 1.51 let other threads take what lies in the place, and 1.52.2 took that back because it made other programs slower.

## Not solved by this
**More long calculations than threads and spare ones together still hold up all others.** The spares move this limit and do not take it away. With two threads and two spares, a short request beside four long calculations took 95 to 570 ms and beside eight up to 1.4 seconds, as long as it takes until one of them ends. Go takes about 30 ms beside four, because it interrupts a task after 10 ms. For that, the machine code would have to be able to stop at any place, or to look again and again whether it should. Until then, a service with many long calculations gives them a limit of its own, with `Lock.new(at_most: ..)`, as for passwords.
