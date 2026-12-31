# 0128 — Making and Freeing an Object Asks Nothing

**Date:** 2026-12-31

**Status:** decided. It is about the runtime library of native programs.

## Context
A value that is no number is an object of its own, and small ones are made and freed all the time: a pair, an `Option`, a record as the key of a map. In a program that walks through a tree, an object cost about 240 instructions besides the fields that are written into it.

Most of them were questions with the same answer each time. Are objects checked? Which of the 44 sizes is it? Has this thread memory of its own already, and is it still alive? When an object was freed, a list of 16 places on the stack was made for what it holds, and each object went onto it before anybody asked whether that was its last reference.

## Choice
**The usual case asks only the list of the thread.** Each thread has a list of free blocks for each size (the `README.md` of `asterion-runtime-objects` says where they come from).

- **To make an object,** the first block of the list is taken. If there is none, the long way begins.
- **To free one that holds no others,** its block goes onto the list if that has room. If not, the long way begins.
- **Whatever is not usual has an empty list without room.** That holds for a thread that begins or ends, and for a program whose objects are checked or sampled: its blocks are in other lists. So the usual case needs no question for any of them, and nobody can forget one.
- **What is freed together is a list through the objects themselves.** The count of an object that nobody has any more is not needed, so it holds the address of the next one. Only objects whose last reference is gone come to that list. A long chain or a large array takes no other memory and no deep stack.

The order in which objects are freed is the same as before, and so is how much memory a thread keeps: at most twice a batch of each size, which is 32 KiB or less for the small ones.

## What the usual case is
This is all that code needs which makes or frees an object itself, without a call:

| | What it does |
|---|---|
| make | read the first block of the list; none: call. Read the next block from it, write that as the first one, add one to the room |
| free | the count is 1, the mask is 0, or it is a text; the class of the block, from its address; no room: call. Take one from the room, write the first block into this one, and this one as the first |

The list is in a place of the thread. Code that waits can go on in another thread, so its address has to be found anew each time and is never kept.

## What it gives
Instructions, stepped through one by one:

| | before | after |
|---|---|---|
| make an object | 103 | 21 |
| free one that holds no others | about 130 | 39 |

Time, the least of 10 runs in turns on a busy machine:

| Program | after / before |
|---|---|
| a walk through a tree of variants, with an `Option` as the result of each step | 0.34 |
| `Option` with a pair in it, out of functions that call each other | 0.59 |
| tasks as records in an array, each with a queue (`scheduler`) | 0.58 |
| a search tree with `Option` for its branches | 0.64 |
| a search over a grid, with records as keys of a map | 0.78 |
| grouping by a pair | 0.87 |

Among the benchmarks, `failures` takes 0.41, `trees` 0.62, `search_tree` 0.72, and `json_read` 0.75 of the time. Programs that make few objects take as long as before.

The most memory that a program uses is the same, but for up to 0.4 MB: a thread that needs memory of a size for the first time takes 16 blocks and not one, so it uses some pages earlier.

## How we know that it is right
- With `ASTERION_CHECK_OBJECTS`, the programs above make the same number of objects, with the same bytes, and all of them are freed.
- Tests free a chain of 300,000 objects on a stack of 64 KiB, an array whose elements others still have, and an object with more than 64 fields, and count what a thread keeps.
- Miri runs the tests of counting and freeing, and those of the lists: threads that pass blocks on in a ring, so that batches go through the lists of all threads, and a thread that ends. If two threads have the same block, it reports that both write into it, which we tried with a mistake on purpose. The lists that all threads share have a lock of the standard library and no order of memory of their own, so we did not add `loom`, which would be a new dependency.
- On arm64, the functions that find the list of the thread are never part of another one, as before, so no address is kept while a task waits. We read the machine code, but had no such machine to run it on.

## What we looked at
- **The usual case written into the program.** It saves 3 of 246 instructions where a record takes the place of another one, and none in a tree. Cranelift cannot read the memory of a thread, so a register would be lost everywhere for that. A build of `app_registry` takes 14 % longer, and its code gets 39 % larger.
- **A function for each size,** chosen by the compiler. It could save about 14 of the 21 instructions to make an object. But it would have no note for the profiles, so the signal handler that walks over the calls has to learn that case. It can come later.
- **Freeing in assembler.** It saves another 13 instructions for an object that holds no others. That was 7 % of the time in one of six programs, and nothing in the others, for a text of its own on each kind of processor.
- **A smaller head for each object.** Objects that are 16 bytes larger make these programs up to 6 % slower, so smaller ones would save little time. They would save memory, but everything that reads an object has to learn it.
