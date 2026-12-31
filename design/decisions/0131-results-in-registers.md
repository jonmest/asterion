# 0131 — Results in Registers

**Date:** 2026-12-31

**Status:** decided. It goes on from decisions 0109 and 0120, and is only about the native target.

## Context
A function that gives back two values made an object for them, and nearly every caller opened it at once. A call that gives back a pair took 39 ns, and 2 ns in Go. `Option` and `Result` are such objects as well, so every reader, search, and check paid for it.

## Choice
**A function gives back the parts of an object in its place, if it always makes the object itself** (`whole/results/` of `asterion-mir-simplify`).

- **The words:** first the variant, if there is more than one, then the fields. Two variants share a word if they have a field of the same class at the same position. An object inside is given in words as well, if it is always made right there: `Option[(i64, usize)]` is three words. At most five.
- **Which functions:** every `Return` gives an object that was made in the function, one without fields that is a part of the program, or the result of another such function, also of itself. All calls name the function. And some caller opens the result, or somebody who does gets it from there.
- **The caller** uses the words. If it needs the object, it makes it from them, once, as the function did before.
- **In MIR** there are two new things. `further` before a `Return` has the other words, and `further` after a call takes them. Each word is a local with its own class, so the counts and the check treat it like every other one.
- **In machine code,** such a function has the calling convention `Tail` of Cranelift, with more registers for results: eight on x86-64, and six on arm64, where Cranelift keeps two of them back. `SystemV` has two, and the value and the stop signal need both. All other functions stay as they are.

A program for a debugger does not go through the simplifier, and has the objects.

## How we know that it is right
The check of MIR (`[ARC-19]`) has a rule of its own, in every build of the compiler: each `Return` gives as many words as the function says, a caller takes each of them once and right after the call, both agree on which are objects, and nobody calls such a function without its name. Tests make each mistake on purpose. A new kind of random programs (`--kind results`) makes functions that give all kinds of results on to each other and to themselves.

A panic lists the same calls, a stack that runs out is found, and a profile names the functions; there is a test for each.

## What we measured
The times are from an earlier state, on a busy machine: the least of several runs, so they are rough. The counts are of the last state.

| | Before | After |
|---|---|---|
| A call that gives back a pair | 38.9 ns | 2.9 ns |
| Reading an expression, a tree of small results (`reader`) | 8.5 ms | 3.3 ms |
| Evaluating a tree (`walker`) | 7.9 ms | 2.6 to 3.0 ms |
| Objects in `data/recent` | 154,226 | 120,816 |
| Objects in `data/scheduler` | 784,360 | 676,366 |
| Objects in `text/json_read` | 933,064 | 764,228 |
| Objects in `text/csv` | 900,090 | 830,084 |
| Objects in `numbers/fannkuch` | 115,937 | 35,298 |
| Objects in `numbers/sieve` | 157,010 | 78,512 |
| Instructions in the code of `app_registry` | 126,542 | 126,692 |
| Instructions in the code of `exchange` | 239,806 | 239,065 |

In all other benchmarks that we counted, the number of objects stayed the same, or was one or two less. In `json_read`, `csv`, `scheduler`, and `fannkuch`, the processor ran 5 to 12 % fewer instructions (earlier state).

**Five words** are what fits on every machine: arm64 has six registers for results, and one has the stop signal. The first version had six words, and every larger program failed to compile for arm64. The limit is now a number of the ABI (`RESULT_WORDS`), a test compiles functions at the limit for both machines, and the check of MIR refuses more. x86-64 has room for seven. But the same limit gives the same MIR on both, so the random programs test it for both. In an earlier state, `json_read` made 796,825 objects with four words and 771,819 with six, and `csv` 860,147 and 830,147. Five are between that. The counts in the table are from the version with six.

**What is open:** `basics/failures` was about 20 % slower in three of four measurements, with the same number of instructions. We do not know why. Nobody measured the time to build after the last changes: the pass took 14 ms of 460 for `app_registry`, and the functions that it changed get simpler once more.

## What we looked at
- **Functions of which only some `Return`s make the object.** In `app_registry` these are 22 of 547 functions that give an object, in `exchange` 34 of 748. Not worth a second form.
- **A piece of code that callers share** to make the object again. The code did not get larger, so nobody needs it.
- **Functions of the runtime library.** Only 14 give an `Option` or a `Result`, and none gives a tuple. Most of them wait, end a request, or open a file or a package. The two others make text of bytes and a character of its number. The last element, a key of a map, and `split_once` are written in Asterion, so they are covered.
- **Results of closures and of functions of traits.** Their callers do not know which function runs.
- **An address where the caller wants the result,** as `SystemV` does it for large results. It writes to memory what fits in registers.
