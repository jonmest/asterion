# 0135 — Memory That Nobody Uses Goes Back

**Date:** 2026-12-31

**Status:** decided. It is about the runtime library of native programs, and goes on from [0128](0128-making-and-freeing-an-object-asks-nothing.md).

## Context
Blocks that a program freed wait for the next objects of their size, which makes those cheap. They waited for ever: a program that needed 576 MB for a moment kept 446 of them for as long as it ran. A server runs for months.

## Choice
**Somebody looks at the free blocks every ten seconds while something is freed.** What lay in the lists of all threads since the last look is idle. A page whose blocks are all idle goes back to the system, also if other pages of its slab are in use. A slab of which all pages are gone can become one of any size.

- **The first thread of the process looks.** Until now it only waited for the end of the program, so there is no new thread. After a look that took long it waits a hundred times as long, so that looks take less than a hundredth of a core.
- **A program that rests is not woken.** If nothing was freed since the last look, nobody looks.
- **A free block is in no list exactly if a page that it touches is gone.** So nobody has to note which ones those are.
- **A thread that rests puts its own free blocks where a look finds them,** and takes them again when it goes on. They are few, but each can keep a page.
- **What a look cannot give back, it sorts by page,** so that what the program needs next gathers on few pages.
- **Large blocks** come from `malloc`, which gives them back at once. The few that we keep go at the second look.

## What it gives, and what it costs
| Program | MB at the peak | MB after 30 seconds, before | now |
|---|---|---|---|
| 8,000,000 pairs and 800,000 texts, all let go of | 501 | 435 | 1 |
| A cache of 150,000 entries that keeps every hundredth | 40 | 40 | 26 |
| Work on all threads | 7 | 7 | 3 |
| Large arrays | 92 | 5 | 2 |

- **The cache really uses 0.5 of its 26 MB.** The rest are holes: its 1,500 entries lie so far apart that nearly every object keeps a page of its own. Fewer objects for each entry would help there.
- **A program that goes up and down every 2 seconds** pays nothing: it uses the same pages as before.
- **One that does so every 22 seconds** fills its pages anew. For 60 MB that takes 60 to 90 milliseconds each time, with the looks.
- **Making and freeing an object** is as fast as before.

## What we looked at
- **To move objects that are in use.** A page with one of them stays, so a cache that keeps every hundredth entry keeps most of its pages. Compiled code has the addresses of objects, so nobody can move them. Go has the same limit.
- **To give back at once.** A program that goes up and down would pay for each page again and again.
- **To take the blocks of a thread that rests from outside.** Tokio runs code on such a thread, which can make objects.
