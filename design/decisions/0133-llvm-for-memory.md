# 0133 — LLVM's Functions for Memory, on Top of musl

**Date:** 2026-12-31

**Status:** decided. It is about native programs.

## Context
A native program is linked with musl, so `memcpy`, `memmove`, `memset`, and `memcmp` came from there. Rust calls them for every slice that is copied, filled, or compared, and all C code in the program does too. Those of musl are made to be small:

- On x86-64, `memcpy` begins with an instruction for long pieces, `rep movsq`. A piece of 1 to 20 bytes takes 20 to 40 ns. Making the object that it goes into takes as long.
- `memcmp` is a loop over bytes on every processor. Two equal texts with 16,000 characters took 8,650 ns.

Nearly every text of a program is short, and every key of a map, every sorted text, and every name of a header is compared. No single function showed it, because it was in all of them.

## Choice
**These functions, and `bcmp`, come from LLVM's C library. The rest stays with musl.** The crate `asterion-runtime-memory` has 125 files of LLVM 23.1.8, unchanged, with 8,500 lines, their licence (Apache-2.0 with the exception of LLVM), and their digests, which `cargo xtask check` compares.

**Code that others maintain and test comes before our own,** unless ours is little work to keep or theirs is much slower. That is why it is not the 200 lines of Rust below.

- **LLVM chooses its way when it is compiled.** On x86-64 it gets the level x86-64-v3, which compiled code needs as well ([0122](0122-processors-of-the-last-ten-years.md)), and on arm64 what every such processor has.
- **Large pieces go to the processor.** From 16 KiB on, `memcpy` uses `rep movsb`, with a switch of LLVM. `memset` has no such switch, and took up to three times as long as musl for 8 MiB. So `memset.cpp` is ours: from 256 KiB on `rep stosb`, and LLVM's function below that.
- **Whoever builds the runtime needs `clang++`,** and 16, 18, 19, and 23 do. LLVM tests these files with it. GCC 13 stops at one of its own headers, which asks for `malloc`, and we did not look for a way around that. A user of `asterion` needs nothing new, and a program is still one file that runs on every Linux.
- **All five are always linked in** (`+whole-archive`). If one were missing, that of musl would come in and bring a second `memcpy`, which the linker refuses. So Rust, SQLite, `ring`, and librdkafka use the same ones.

**The processor is asked before the first copy.** musl copies memory before `main`, and so an older processor would have ended the program with a signal, before the sentence of 0122. Now a program for x86-64 begins with 175 instructions of ours (`compiler/runtime/src/processor.rs`), which ask the processor and go on to the start of musl. They are in assembly, because a first version in Rust worked in one kind of build and crashed in the other: Rust called functions through a table of addresses that musl had not put right yet. Now nothing in it has an address from outside but the start of musl, which is at a fixed distance. A debugger that went through it step by step saw no other function and no register of AVX before the start of musl. The sentence is the same as before.

**Comparing secrets does not use these functions.** `memcmp` ends at the first difference, as that of musl did. Secrets are compared by `ring` (`secrets::same`), and inside of other crates by `subtle`. What overwrites them is `zeroize` and `memory::wipe`, which write each word for sure.

## What it gives
ns, the least of two runs, on a busy i9-9900K. "Ours" is the version in Rust, with what every x86-64 processor has. LLVM without AVX2 is what we would have without 0122.

| | musl | Ours | LLVM without AVX2 | LLVM | glibc |
|---|---|---|---|---|---|
| Copy 1 to 16, mixed | 31 | 5.8 | 6.5 | 5.8 | 6.7 |
| Copy 1 to 100, mixed | 29 | 8.9 | 7.1 | 7.3 | 6.8 |
| Copy 1,000 | 31 | 33 | 27 | 19 | 14 |
| Copy 1,000,000 | 33,400 | 34,200 | 45,000 | 33,500, with the switch | 34,100 |
| Compare 1 to 16, mixed | 12 | 7.1 | 8.4 | 8.4 | 3.7 |
| Compare 1 to 100, mixed | 35 | 8.3 | 15 | 8.3 | 7.3 |
| Compare 1,000 | 520 | 41 | 116 | 31 | 19 |
| Fill 4,000 | 62 | not written | 75 | 37 | 55 |

## What we looked at
- **Four functions of our own in Rust,** about 200 lines with two loops in assembly. They are as fast for short pieces, and passed the same tests. Nobody but us would test and mend them.
- **`compiler_builtins` with its feature `mem`.** They are for systems without a C library, and begin with the same instruction for short pieces.
- **The crate `memchr`** compares fast, but only our own code would call it, and copying would stay as it is.
- **glibc.** Built into a program, it loads files of the system while the program runs, and its licence would reach into the programs of users.
- **Two versions of each function, chosen at the start.** Not needed since 0122.

## How we know that they are right
A mistake here breaks everything, and silently. LLVM tests these functions as well, but looks at the contents of pieces only up to 399 bytes, and in none of its tests for pages that nobody may read above 1,023. So nothing of theirs runs the way for 16 KiB and more. And **code of others is not right because it is theirs**: `memchr` of the same release finds nothing or the wrong place in the form that reads 32 bytes at once, and both fast forms find a byte directly behind the end. LLVM has repaired both since, but not in this release. The same kind of test finds them, and we do not take that function.

So a program compared all five with a simple loop, byte by byte, with a page that nobody may read directly before and directly behind each piece:

- `memcpy`, `memcmp`, and `bcmp` with every length from 0 to 600 and every place of both sides within 64 bytes, at the start and at the end of the memory: 4.9 million pieces, each with its surroundings, and each with one byte changed.
- `memset` with the same lengths and places and four values: 310,000 pieces.
- `memmove` with the same lengths and some up to 4,096, moved by every distance from 0 to 80 and some up to 2,000, in both directions: 216,000 pieces.
- All five with lengths on both sides of 16 KiB and of 256 KiB, where the processor takes over, with every place of the target within 64 bytes: 4,608 pieces.
- `memcpy`, `memcmp`, and `memmove` with lengths from 1 to 8 MiB, one more, and one less.

**Every line that is built for x86-64 has run in it.** A build that counts showed that. What did not run are the ways for other settings of LLVM, which are not in the program. That was on one processor, an i9-9900K, and with each of the four versions of Clang.

**Nobody of us has run the ways for arm64.** They compile. The tests of the crate run on such a machine with the checks on GitHub, which this decision adds.

**It finds mistakes:** four on purpose, one each in `memset`, `memcpy`, `memmove`, and `memcmp`, such as a last byte that is not looked at, all ended it.

A part of the program runs with the tests of the crate.
