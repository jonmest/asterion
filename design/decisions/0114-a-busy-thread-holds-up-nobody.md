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

**All work of the runtime library that waits goes into the same lines,** and not only tasks: connections, the clients of databases, gRPC. `begin` and `begin_for` start it. If Tokio started it, a task that wakes a connection would put it into the place from which no other thread can take it, and it would wait until that task has calculated. That was so before: a part of an answer that was sent before a long calculation arrived after it. The type that the rest of the runtime library gets of Tokio has no `spawn`, and a pattern of `just quick` refuses the other ways. So new code cannot go past the lines by mistake.

**Tokio stays below.** It waits for connections and timers, and runs the rounds in which a thread works through its line. A round ends after 32 turns, so that connections and timers get theirs.

**A connection sets the time limit for the head of a request only if the head does not come whole.** It was set for each request and taken away at once, and because it was due before all other timers, it woke the thread that waits for them.

| Calls to wake a thread for each request | Before | Now | Go |
|---|---|---|---|
| 1 connection | 2.0, and 1.6 for the wait of Tokio | 0 | 1.2 to 1.3 |
| 16 connections | 0.31, and 0.21 | 0.05, and 0.01 | 0.21 |
| 64 connections | 0.20, and 0.10 | 0.05, and 0.01 | 0.15 |

With one connection, a request is now three calls of the system in all: one read, one write, and one wait.

**How this was counted.** `strace` stopped the program only at the calls that wake or wait (`--seccomp-bpf`). An earlier count, 2.9 for each request with 64 connections, came from `strace` stopping it at every call. That makes each call take many times as long, so threads run out of work and sleep that would not have slept, and then have to be woken. A count with many connections is only worth something if counting does not slow the program down.

## What we did not choose
**A smaller repair alone.** The first one gave a kept task to Tokio, so that it takes the place and what was there moves to the queue. That ended the worst case and stays true as a rule, but each task still woke a thread.

**The switch of Tokio that turns the place off,** `disable_lifo_slot`. It is one line and gives the same times, and the programs of `benchmarks/tasks` were up to a tenth faster with it. But it is only there if everything is compiled with `--cfg tokio_unstable`. Tokio may then change or remove it in any version, also in one that only repairs something, so each update would have to be read for it. The flag belongs in every way in which we build the runtime library, for each machine, for Kafka, for tests, and for a release, and one that is forgotten does not compile. It turns on parts of Tokio that we do not use, and a program is 220 KB larger. Above all, without the place everything that Tokio itself runs next also wakes a thread.

**A newer Tokio.** Version 1.51 let other threads take what lies in the place, and 1.52.2 took that back because it made other programs slower.

## Not solved by this
As many long calculations as there are threads still hold up all others: nothing takes a thread away from a task that calculates.
