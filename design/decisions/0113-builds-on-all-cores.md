# 0113 — Builds on All Cores

**Date:** 2026-12-30

**Status:** Decided. It is built.

## Context
`asterion check` of `examples/app_registry`, which has 19 files, took 0.17 seconds, and `asterion build` 1.7 seconds on a quiet machine and 3 on a busy one. It used one core. Whoever changes a line and looks at the result waited for that each time.

We measured each step before we changed one. More than half of the time was Cranelift. The rest was spread over many steps, and some of them did the same work twice.

These are milliseconds before and after, the least of 12 and of 24 builds in turns, on a machine with 8 cores (16 threads) that others kept busy. `exchange` is the program `examples/exchange/exchange`.

| Step | Smallest program | app_registry | exchange |
|---|---|---|---|
| Reading and parsing, most of it the standard library | 41, 23 | 160, 62 | 160, 80 |
| Names, types, and Core of the program | 9, 2 | 68, 43 | 241, 235 |
| Types and Core of what it reaches of the library | 5, 4 | 154, 163 | 270, 273 |
| Steps on all of Core, and closures at their calls | 0, 0 | 58, 60 | 114, 116 |
| Lowering to MIR | 0, 0 | 29, 31 | 48, 50 |
| Reference counts | 0, 0 | 199, 62 | 326, 98 |
| The two checks of MIR | 0, 0 | 128, 28 | 203, 44 |
| Machine code | 4, 2 | 1,757, 113 | 2,884, 238 |
| The start program, the executable, and `dist` | 117, 30 | 504, 30 | 317, 43 |
| Giving back memory | 5, 2 | 33, 12 | 42, 21 |
| **All** | **190, 70** | **3,127, 646** | **4,662, 1,261** |

When the machine is quieter, app_registry takes 0.42 seconds instead of 1.69. A program with 20 modules, `build large` of `just bench around`, takes 0.49 seconds, as in Go, and 3.7 times less than before. `asterion run` and `asterion test` go the same way: `examples/word_count` starts after 0.17 instead of 0.41 seconds, and the tests of `exchange` take 1.8 instead of 4.6. `asterion check` of app_registry takes 0.13 instead of 0.17.

The counts and the simplifier of decisions 0108 and 0109 came at the same time and changed the steps after Core. With them, in milliseconds, on one core as they were and on all cores, the least of 20 and of 10 builds in turns:

| Step | app_registry | A `match` with 1,800 arms |
|---|---|---|
| Up to Core | 251, 244 | 34, 34 |
| Lowering to MIR | 13, 19 | 3, 4 |
| The simplifier | 183, 58 | 22, 37 |
| Reference counts | 23, 14 | 3, 3 |
| The three checks of MIR | 105, 26 | 79, 90 |
| Machine code | 571, 52 | 313, 270 |
| The start program, the executable, and `dist` | 272, 11 | 75, 3 |
| **All** | **1,556, 441** | **625, 488** |

One long function is the work of one core, so there only the start program and the inner checks of Cranelift are won. The steps before get a little slower while another core reads and hashes the start program. We did not look for the reason.

## Choice
**What is repeated goes first, and then the cores.** The start program was hashed twice for the record of a build, the lines of all modules of the library were looked for twice, its indexes were parsed again, and Cranelift checked its code five times. This helps on a machine with one core as well.

**Threads are in one place,** `Cores` in `asterion-span`. `Cores::map` gives each processor the next part of a list, and puts what they made in the order of the list. `Cores::both` does two different things at once, and `Cores::map_after` begins a part when those that it needs are done. All of it is some 250 lines on `std::thread::scope`. The crate `rayon` would do the same with a pool of threads, and brings five more crates. We start threads some ten times in a build, which costs less than a millisecond each time, so a pool wins nothing.

**The output never depends on the number of cores.** Work is shared that needs nothing of the other parts: parsing a file, adding the counts to a function, its check, and its machine code. What a function takes over from its callers is found for all functions together, on one core (decision 0108). What gives numbers to names, functions, or texts stays in one thread and in its order. Tests build two examples with one core and with all, and compare each byte (`[ARC-25]`).

**The simplifier (decision 0109) goes along the calls.** It needs the simpler code of what a function calls, so a function begins when that is done, and the function with the longest line of others waiting for it comes first. Functions that call each other in a circle are done one after the other by one core. We also tried steps: all functions that need only what is done, then the next ones. Each step waited for its slowest function, and it took nearly three times as long. The places of code that is copied get numbers of the function at first, and the last ones when all is done.

**A step gets the number of cores from whoever calls it,** as it gets files. Only the command line asks the system, once for each step. It takes what the process may use, so the limit of a container and `taskset` count.

**There are no more threads than parts,** and whoever cuts the work makes a part worth more than a thread: 8 functions for machine code, 32 for a pass. A program with a handful of functions starts none for them.

**Threads have a stack of 16 MiB.** That of `std` has 2 MiB, less than the first thread of a program has, and deeply nested code would have ended a build in one thread and not in the other. Only what is used of it takes memory.

**Cranelift checks what it gets once, and its own steps only in a debug build of the compiler.** It has a check of its code, which was on because that is its default, and ran before the first step and again after four others. It took a third of the time for machine code. The first run finds mistakes of ours. It stays in every build and is reported as a mistake of the compiler, as before. The others find mistakes of Cranelift. All our tests run a debug build, in which they stay: the tests of all examples and of the library, the programs for the rules, the random programs, and app_registry and `exchange` as a whole.

What is given up: a mistake in Cranelift that only the program of a user shows no longer stops the build of a release.

Processor time of `asterion build` with and without the checks after its own steps, measured in turns:

| Program | With | Without | With | Without |
|---|---|---|---|---|
| app_registry | 2.85 s | 2.35 s | 2.71 s | 2.26 s |
| exchange | 4.28 s | 3.56 s | 4.32 s | 3.49 s |

Others who use Cranelift do the same:
- Wasmtime switches it off when it makes its settings (`builder.set("enable_verifier", "false")` in `crates/cranelift/src/builder.rs`). `Config::cranelift_debug_verifier` turns it on: "largely only useful for the developers of wasmtime itself. The default value for this is `false`".
- The Cranelift backend of rustc runs it if the backend was built with debug assertions, or if `-Zverify-llvm-ir` or `CG_CLIF_ENABLE_VERIFIER=1` asks for it (`enable_verifier` in `src/lib.rs`).

We did not find that either of them runs the first check in a release, which we do.

**The hashes are begun early.** The executable begins with the start program, so its hash goes on from that of the start program, which another core calculates while the machine code is made. The record in `dist` is the same as before.

`asterion-mir-simplify`, `asterion-mir-counts`, `asterion-mir-verify`, and `asterion-codegen-native` may use `asterion-span` for this.

## What it costs
- **Memory of the compiler:** 145 MB instead of 132 MB for app_registry, 197 MB instead of 154 MB for exchange, and 31 MB instead of 38 MB for the smallest program. Each thread has the code of one function in memory.
- **Processor time:** a build of app_registry needs 2.1 seconds of it with all cores, 1.3 with one, and 1.7 before all this. Two threads on one core slow each other down, and so does memory that one thread takes and another gives back. When 16 builds run at the same time, all of them are done in 2.7 instead of 3.9 seconds.
- The functions that share their work have the cores as a parameter.

## What we did not choose
- **Another way to give out memory,** such as `mimalloc`. With `tcmalloc` in its place, the passes on MIR were faster, and the whole build by a tenth at most. It would be a crate with C code.
- **Checking the library on several cores.** What the program reaches of it is found while it is checked, and the syntax trees and what is kept for each declaration belong to one thread. It would change much of the front of the compiler, for a tenth of a second at most.

## Reconsider if
- A build of an ordinary program takes longer than half a second on an ordinary machine.
- Another step on Core takes longer than the types: the passes there go from function to function as well.
