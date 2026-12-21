# 0031 — Native Programs for arm64

**Date:** 2026-12-22

**Status:** Accepted, 2026-12-22

## Context
The native target of `0027-the-native-target.md` and `0029-the-native-spine.md` built executables for x86-64 Linux only. Many servers have arm64 processors, and a program should be built for them from any machine.

## Choice
1. **Names.** `--target linux-x64` and `--target linux-arm64` name a machine. `--target native` is the one that the compiler runs on. `Machine` in `asterion-abi` lists them.
2. **Start programs.** They are built once for each machine, as before. Those for this machine keep their names, and those for the other one end with its name, as `asterion-start-linux-arm64`. `just runtime` builds only the first, and `just runtime-for linux-arm64` the second, with `clang` for the C of `ring` and the linker `rust-lld` that comes with Rust. The compiler reads from the ELF header of a start program which machine it is for, and refuses the wrong one.
3. **Code.** The same translation to Cranelift serves both. Cranelift gets the feature `arm64`, which is no new package. The image has three more kinds of references: `bl`, and `adrp` with `add`. Code for arm64 has none that hold an address, so it is never changed when it is loaded.
4. **Pages.** A kernel for arm64 has pages of 4, 16, or 64 KiB, and a file is mapped at a multiple of them. So the parts of an image for arm64 start at multiples of 64 KiB. This makes a file less than 256 KiB larger. The loader needs no size: it takes the code to end where the data starts. The guard area of a fiber already asks the system.
5. **Running elsewhere.** `run` and `test` for the other machine start the executable through the program that `ASTERION_RUN_WITH` names, such as `qemu-aarch64-static`. Without it they try to start it, as Linux can be set up to do this by itself, and say so if that fails.

## What other threads change
x86-64 hides a missing atomic instruction or a wrong order, and arm64 does not. Every place where compiled code touches memory that another thread may change was read again:

| Place | Why it is right on arm64 |
|---|---|
| `Dup`, `Drop`, and `SetField` read a count | One aligned load of 8 bytes, which is what Rust makes for a relaxed atomic load too. Only its sign is used when the object is shared, and a shared object stays shared until it is freed. A positive count belongs to one task |
| `Dup` and `Drop` write a count | Only a positive one, which no other thread sees |
| Counts of shared objects | Only the runtime library changes them: adding is relaxed, letting go is acquire and release, so the thread that frees sees every use before. arm64 gets `ldadd`, or a loop of `ldaxr` and `stlxr` on older processors |
| `Reusable` compares a count with 1 | A shared count is negative, so an object that is changed in place is never shared |
| An object becomes shared (`share`) | Before others can reach it. It is handed over through a lock or a queue of Tokio, which release and acquire |
| The variables of a `handle` that tasks share | Read and written only by the clause that has the turn. Taking it acquires and giving it back releases |
| Values outside of functions, static objects, and the table of runtime functions | Written before the first task starts, and only read after |
| The code itself | The kernel makes new code visible to the processor when `mprotect` makes its pages executable |

A second danger is in the runtime library. A task may go on on another thread after a wait, and on arm64 the address of a value of the thread is a word that the Rust compiler may keep across the wait. The functions that read such values are therefore never inlined, now also those of the allocator on arm64. The machine code of the whole start program was searched for an address that is kept across a wait, and has none. `catch_panic` keeps one, and is only for tests, whose tasks all run on one thread.

## What it costs
- `asterion` is larger by the arm64 part of Cranelift.
- The start program for arm64 is loaded at a fixed address, because Rust makes no other static programs for that target by default. Compiled code, the stack, and objects are still at addresses that change with each start.
- Every developer downloads the Rust standard library for both machines (`rust-toolchain.toml`).

## Rejected
- **A name of the machine on every start program.** It is more regular, but every place that installs them would change for no gain.
- **Pages of 4 KiB for arm64.** The program would then stop at its start on kernels with larger pages.
- **`aarch64` as the name.** `x64` and `arm64` are the names that Node and container registries use.
- **Newer instructions for counts (`ldadd` without a test for it).** Programs would not run on the first generation of arm64 servers. The library functions that Rust calls choose at the start.

## Reconsider if
- A random test on a real arm64 machine finds a difference: an emulator on x86-64 does not show wrong orders of memory.
- Programs have to run on macOS or Windows: they need start programs, and signals and pages, of their own.
