# 0114 — A Busy Thread Holds Up Nobody

**Date:** 2026-12-30

**Status:** Decided. The first part is built. The queue for each thread and the one that watches them, below, are the next part and not built yet.

## Context
A service on two cores answered short requests while a long one, which calculated for 46 ms, came ten times in a second. The slowest hundredth of the short ones took 38 ms, although the second thread had time for them. With the long work in a program of its own on the same two cores, it took 4 ms.

Tasks run on the threads of Tokio. Tokio keeps the piece of work that a thread began or woke last in a place of its own, and that thread runs it next. No other thread can take it from there. Most work gets faster by that, because what it needs is still in the cache of that core. But it relies on the work before it being short, and a task of a program can calculate for as long as it likes:

1. The task that takes requests starts a task for one, and then waits for the next request. That wait is a piece of work of Tokio, and lies in the place of the thread.
2. The thread then ran the new task directly, from a place of our own beside that of Tokio.
3. The new task calculated, and until it was done, nobody waited for requests.

The same could happen to the piece of work that hands on what a busy thread keeps back, and to the second task that a task starts while all threads are busy. Then a task waited for the end of another one, for however long that took.

## Choice
**A thread does not run a kept task itself, but gives it to Tokio, which runs it next.** The task takes the place of the thread, and what was in it moves to the queue, where every thread finds it. That is one more turn through Tokio for each such task, which cannot be measured in the programs of `benchmarks/tasks`, and no thread is woken for it, because a task is kept only while none is free.

**What hands on kept tasks goes to the queue as well, and so does a task that finds the place for kept ones taken.** An empty piece of work takes their place at the thread, as for a task that goes to a free thread.

The rule for whoever changes this: nothing that somebody else waits for may lie in the place of a thread while a task of the program runs there.

## What we did not choose
**The switch of Tokio that turns the place off,** `disable_lifo_slot`. It is one line and gives the same times, and the programs of `benchmarks/tasks` were up to a tenth faster with it. But it is only there if everything is compiled with `--cfg tokio_unstable`. Tokio may then change or remove it in any version, also in one that only repairs something, so each update would have to be read for it. The flag belongs in every way in which we build the runtime library, for each machine, for Kafka, for tests, and for a release, and one that is forgotten does not compile. It turns on parts of Tokio that we do not use, and a program is 220 KB larger. Above all, without the place every task that wakes another one also wakes a thread, which is what the next part is to end.

**A newer Tokio.** Version 1.51 let other threads take what lies in the place, and 1.52.2 took that back because it made other programs slower.

## Not solved by this
- As many long calculations as there are threads still hold up all others: nothing takes a thread away from a task that calculates.
- A task that hands a part of an answer to the connection and then calculates, without waiting in between, keeps that part back until it waits or ends.
