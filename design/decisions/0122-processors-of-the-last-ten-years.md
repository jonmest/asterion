# 0122 — Processors of the Last Ten Years

**Date:** 2026-12-31

**Status:** decided. It is about native programs on x86-64. Those on arm64 stay as they are.

## Context
Compiled code used only what every x86-64 processor has since 2003. So a function that rounds a number took some 20 instructions in place of one.

## Choice
**A native program for x86-64 needs a processor of the level x86-64-v3.** Intel makes them since 2013 (Haswell), AMD since 2015 (Excavator). Red Hat Enterprise Linux 10 asks for the same level.

**The cost:** some small processors of Intel do not have it, although they are younger: Celeron, Pentium, and Atom up to about 2021, as in cheap laptops and small servers at home. Native programs do not run there any more.

- **An older processor gives a sentence, not a crash.** The runtime library is built for every x86-64 processor. It asks for each thing that compiled code uses before it runs any, says what is missing, and ends with 70.
- **One list.** `X64_NEEDS` of `asterion-abi` is what the code generator turns on, and what the start asks for. It is a part of what a start program and the compiler have to agree on.
- **`asterion` itself runs on older processors,** and builds for others.

**No result changes.** Cranelift does not join a multiplication and an addition into one step with one rounding, so a program calculates the same on both targets.

## What we looked at
- **Two versions of each function, chosen at the start.** Twice the code, for processors that hardly run servers any more.
- **An option of `build`.** Then most programs would not have it, and people would have to know of it. If somebody needs older processors, it can come: nothing in the language depends on this.
- **The level x86-64-v4 (AVX-512).** Many new processors for desktops and laptops do not have it.
