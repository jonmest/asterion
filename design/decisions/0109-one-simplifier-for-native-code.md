# 0109 — One Simplifier for Native Code

**Date:** 2026-12-30

**Status:** decided. It is a part of `[ARC-11]`, with the new crate `asterion-mir-simplify`.

## Context
Clean code is made of small functions, `Option`, `Result`, records, and handlers. Each of these made objects that were opened at once: `half(n).unwrap_or(1)` made one object in each round, `checked(n)?` three, and a record that changes in a loop one for each change. In a program with 16 everyday operations, 11 of 13 million objects were of this kind.

There were two steps against it, and each saw only a part. One put functions without effects at their calls, at the end of the lowering. The other one did the same in Core for functions that get a function. Neither looked again at what the other one had made possible.

## Choice
**One step between the lowering and the counts, whose passes go round until nothing changes.** It puts small functions in the place of their calls, and replaces what is known there: a field by what went into it, the variant by its number, a call of a known closure by a call of its function, and the search for a known handler by the handler. Then objects that never leave the function become locals.

- **It works on MIR, not on Core.** In MIR, a record, a tuple, a variant, a closure, and an object of handlers are all the same thing, an object with fields, so one pass does for all of them what Core would need five for. The order of all steps is written out, so no pass has to think about it. It runs before the counts, so no pass has to keep them right. JavaScript does not get slower or larger, because it never sees this step; its engine does much of the same.
- **No pass knows a function of the library.** `Option` is a type like any other.
- **A call is never joined with another one, moved, or left out.** The type of a function says nothing about effects that stay inside: a closure can change a `mut` variable (`[MODE-20]`), and a stream gives another value each time. So the step for calculations that are done twice is not a part of this. It would need a mark at each function of the runtime library.
- **A panic lists the same calls as before** (`[MODE-42]`). The place of the code goes along with it, and `Panic` in MIR has a place of its own.

### The limits
A function of up to 48 statements goes to each of its calls. This is the number that the old step had. A function with a loop goes there only if it gets a closure, a handler, or another object that is known: otherwise nothing in its rounds gets simpler, and its loop shares the registers with all the code around it. Without this rule, `filter` and `fold` were up to twice as slow in a long `main`. A function with 4,000 statements gets no more.

## What it costs and what it brings
Both sweeps of `review/speed`, with 142 and 40 operations, on one core, the best of several runs. In the first one, the data is used once more after the time was taken, so that letting go of it is not a part of the time (see 0108).

| | before | after |
|---|---|---|
| The middle of all operations, first sweep | 1 | 0.87 |
| The middle of all operations, second sweep (`Codec`, dates, streams, tasks) | 1 | 0.80 |
| Objects in 16 everyday operations | 12,972,980 | 1,772,956 |
| The executable of the first sweep | 4,808,736 bytes | 4,759,584 bytes |
| The executable of the second sweep | 13,041,696 bytes | 12,492,832 bytes |
| The time to build the second sweep | 1.77 s | 1.47 s |

The largest gains are where nothing is left to do: `Option`, `?`, and changes of records take 2 to 10 % of the time. The losses that came back in each run are loops over a map and `contains` of a set, which take about a fifth longer. We do not know why: what is left of their loops in MIR is less than before.

### Long functions
The simplifier puts the arms of a long `match` into one block, one after the other. For two walks over the code, that was the worst case: the check of MIR, and the one that finds which checks of numbers are not needed. At each arm, they looked at all locals of the block again. So this record said at first that the time grows with the number of arms, which was not so. Now a local begins at the first statement that names it and ends at the last one, and what two values are compared with goes away with them. No walk looks at a local in between.

Processor time to build a `match` on a number, with a debug build of `asterion`:

| Arms | With the simplifier at first | Now |
|---|---|---|
| 450 | 0.37 s | 0.38 s |
| 900 | 0.68 s | 0.59 s |
| 1,800 | 1.79 s | 1.14 s |
| 3,600 | 5.95 s | 2.33 s |

Thousands of values that are all needed at the same time still take a time that grows faster than their number. That is the choice of registers in Cranelift.
