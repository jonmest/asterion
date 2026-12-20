# 0029 — The Crates, Libraries, and Linking of the Native Target

**Date:** 2026-12-19

## Context
`0027-the-native-target.md` decided to build the native target with Cranelift, a runtime library in Rust, tasks on all cores, and reference counts. It assumed that `asterion` links programs itself with libwild. This record says which crates and libraries the first version uses, and how a program and the runtime library become one executable, because libwild cannot be used as it is.

**libwild is blocked by its licence.** Every version from 0.6 on needs the crate `colored`, whose licence is MPL-2.0, which `compiler/deny.toml` does not allow. Versions 0.4 and 0.5 do not need it, but they bring other versions of `hashbrown`, `cpufeatures`, and `winnow` than the rest of the compiler, which the check of dependencies refuses as well. We stop on libwild and do not change the check.

## Choice

### Crates
| Crate | What it does | May use |
|---|---|---|
| `asterion-abi` | What compiled code and the runtime library agree on: the layout of objects, the image of a program in the executable, and the list of the functions of the runtime library. | nothing |
| `asterion-mir` | MIR (`[ARC-11]`), the lowering of Core to it, the reference counts, and their checks (`[ARC-19]`). | `asterion-abi`, `asterion-core`, `asterion-span` |
| `asterion-codegen-native` | Machine code from MIR with Cranelift, and the image of the program. | `asterion-abi`, `asterion-mir`, Cranelift |
| `asterion-runtime` | The runtime library, and the start of every native program. | `asterion-abi`, `libc` |

`asterion-runtime` lives in `compiler/runtime/` and is a workspace of its own. It is built for another target (`x86_64-unknown-linux-musl`, so that every program is a static executable), with `panic = "abort"`, and it does what no compiler crate may do: it uses `unsafe` code, prints, and ends the process. Its lints are those of the compiler, except that `unsafe` code is allowed with three more checks: every `unsafe` block says why it is sound (`clippy::undocumented_unsafe_blocks`), holds one unsafe operation (`clippy::multiple_unsafe_ops_per_block`), and `unsafe` functions mark their unsafe operations too (`unsafe_op_in_unsafe_fn`). Printing and ending the process are allowed. The compiler crates keep `unsafe_code = "forbid"`.

### Libraries, with fixed versions
- `cranelift-codegen` and `cranelift-frontend` `=0.132.3`, without default features, with `std` and `x86`. 0.132 is the newest version for Rust 1.93, the version of the compiler. Licence: Apache-2.0 WITH LLVM-exception. No `cranelift-module` or `cranelift-object`: the image needs neither (see below).
- `libc` `=0.2.191` in the runtime library: `mmap`, `mprotect`, `fork`, `pipe`, `malloc`.
- `corosensei` `=0.3.4` in the runtime library: stacks of their own for the code of a `handle` whose clauses go on after `resume`, and later for tasks (`0027`). Licence: MIT OR Apache-2.0; it brings `cfg-if` and `scopeguard`, both MIT OR Apache-2.0. The check of dependencies of the compiler, with `compiler/deny.toml`, passes on the runtime library as well (`cargo deny --manifest-path runtime/Cargo.toml check --config deny.toml`).
- `tokio` `=1.54.2` in the runtime library, without default features, with `rt-multi-thread` and `time`: the threads that run the tasks of `main` on every processor core, and their timers (`0027`). Licence: MIT; it brings `pin-project-lite`, Apache-2.0 OR MIT. It makes `asterion-start` 140 KB larger (770 KB to 910 KB). The runtime library is a workspace of its own, so it does not change the dependencies of the compiler.

### How a program becomes an executable, without a linker
The runtime library is built once, as a static executable, `asterion-start`. `asterion build --target native` writes a copy of it, followed by the *image* of the compiled program and a short trailer (`asterion-abi`, `image.rs`). When the program starts, `asterion-start` finds the trailer at the end of its own file, maps the image into memory, fills in the table of its own functions and the addresses that the image lists, makes the code executable, and runs it.

The code of the image refers to itself and its data by distances, which the compiler resolves. It calls the runtime library through the table, whose order is the list in `asterion-abi`. So nothing in the code changes when it is loaded, and no linker is involved at all: the developer installs nothing, and `asterion` ships one extra file of about 0.5 MB instead of a C library, start files, and an archive.

### How `asterion` finds the runtime library
`asterion` reads the start program from the file that the variable `ASTERION_RUNTIME` names, or else from `asterion-start` in the folder of `asterion` itself. `just runtime` builds it and puts it next to the `asterion` of `compiler/target/debug` and `compiler/target/release`; `just install` puts it next to the installed one. A release of `asterion` ships the file beside it. Building the runtime library inside the build of `asterion` (a build script that runs `cargo` for another target) was the other way: it makes every build of the compiler slower and needs the musl target for work that never touches the native target.

`asterion build --target native` writes the executable to `dist/<name of the package>`. `asterion run` and `asterion test` with `--target native` write it to a temporary file, run it, and remove it.

### The toolchain
`compiler/rust-toolchain.toml` lists the target `x86_64-unknown-linux-musl`, which `rustup` installs by itself.

## What we did not choose
- **Allowing MPL-2.0 for `colored`.** It is a small crate for colored text in libwild's messages, and MPL-2.0 is a weak copyleft licence. It is the owner's choice, not ours.
- **The system linker.** It would work on most Linux machines, but a developer would have to install it, which `0027` wanted to avoid.
- **A linker of our own.** Static linking against musl needs thread-local storage, GOT relocations, and more; loading an image is a few hundred lines.
- **A newer Rust.** Cranelift 0.135 and libwild 0.10 need Rust 1.94 or 1.95. The whole compiler would have to move, while other work goes on.

### Effects without moving stacks
A function with effects, and every closure, gives back two words: its value and a *stop signal*. The signal is zero when the function ends as usual. Otherwise it is the token of the `handle` or `try` whose code stops, and the value is the result of that `handle` (`[ARC-26]`). After each call that can stop, the code checks the signal: it ends its own `handle` of that token, or runs the deferred code of the blocks it leaves and gives the signal to its caller. A failure that no `try` catches ends `main` with the same message as on JavaScript. A handler is a closure that the code of the operation calls at once, so a clause that resumes at its end needs no stack of its own.

A `handle` with a clause that does something after `resume` runs its code on a *fiber*: a stack of its own from `corosensei`, 8 MB of address space of which only the used pages take memory, with a guard area that `runtime/src/stack.rs` turns into the panic of a full stack. An operation of such a `handle` puts the fiber aside, and its clause runs on the stack of the `handle`; `resume` goes on with the fiber and gives back the result of the rest of the code. An operation of a `handle` further out passes from fiber to fiber until it reaches its own. A clause that ends without `resume` stops the code that waits with a stop signal that no `handle` catches, so deferred code runs as on JavaScript. A task runs on a fiber as well.

### Tasks on one thread, first

`std/async` runs in the runtime library. Each task has a fiber; a scheduler runs the tasks that are ready one after the other on the stack that started it, which is `async.simulate` or the first `async.scope` of `main`. A task that waits notes what it waits for and puts its fibers aside up to its own; a scheduler inside a task of another one passes a wait of the outer one on, so the inner one stops as a whole. Everything lives in one table of the thread under numbers, which keeps the order of the simulation the same in every run. Tasks, scopes, locks, channels, and publishers are objects of a new kind, `Native`, whose freeing tells the runtime library. The handler of `Async` that the runtime library answers has a tag of its own, so `async.scope` can tell it from a handler of the program; the one of `async.simulate` has the number of its scheduler in the closure of `sleep`. Deferred code with effects tells the runtime library when it runs, so that a task is not cancelled inside of it (EFF-36).

### Tasks on all cores

The table is behind a lock, which is never held while code of the program runs. A simulation keeps running its tasks one after the other on its own stack, in its fixed order (EFF-24). The scheduler of `main` gives each task that becomes ready to the threads of Tokio, one for each processor core, and each timer to the timers of Tokio; the thread that opened the first scope waits until its body ended, or until every task waits and nothing can wake one. A task that is woken while its code still runs, before it was put aside, goes on once it stopped running, so it never runs on two threads. Only the functions that read a value of the thread, which are never inlined, find that value, because the code of a task can go on on another thread after a wait. Each thread has a stack for the handler of a full stack, and notes the fiber that runs on it, so a task that runs out of stack panics as `main` does (EXP-48).

What a task hands to another one is marked shared, so its counts change atomically from then on (`0027`, the scheme of Lean 4): the closure and handlers of a scope or a task, a value sent on a channel or published, and the result of a task. A value stored into an object that is shared already is marked as well, which covers the `mut` state of a handler that tasks use. In a simulation nothing is marked, because its tasks stay on one thread.

A `handle` whose clauses use a variable from outside that can change, directly or through a function value, and that does not handle `Async` itself, has a turn (EFF-33): an object whose state is one atomic word, the task that has it. A clause takes it when it begins and gives it back when it calls `resume`, when it ends however it ends, and around a call whose effects have `Async`. A task that finds the turn taken waits like for a lock, and is not cancelled while it waits, so its clause gives the turn back before it stops. Only tasks of `main` take turns; in a simulation and outside of tasks the calls change nothing, so the order stays that of JavaScript. Without the turn, eight tasks that add 20,000 times each through one clause lost about a third of their additions.

Only the first failure of the tasks of a scope goes on (EFF-35); the runtime library lets go of the others, and of a failure that a cancelled task's deferred code replaces with its own stop. It learns from the stop signal whether the value is an object: the place on the stack that is a token holds a mark with that bit, which compiled code writes when it makes the token, and a fiber starts with a mark of its own and knows the class of its results.

A task of `main` cannot use an operation of a `handle` around its scope whose clauses go on after `resume`: the fiber of that `handle` waits on the thread that opened the scope. It panics with a message that says to put the `handle` inside the function of the task. JavaScript allows this; a later version can pass such an operation to the thread of the `handle`.

## Costs
- Cranelift needs other versions of `hashbrown` and `rustc-hash` than `rowan` does, which the check of dependencies refuses. Every version of Cranelift since 0.112 does. `compiler/deny.toml` therefore skips the two versions that `rowan` needs, and the version of `hashbrown` that `gimli` needs inside Cranelift. That is a change of a check, which a person has to approve.
- The limit of third-party packages in `compiler/ratchet.toml` goes up by the crates of Cranelift: from 61 to 87.
- Every call that can stop costs a compare and a branch, and every function with effects gives back one more word.
- Passing messages between tasks on several cores is slower than on one, because every send, receive, and wake takes the lock of the table and hands a task to Tokio. Eight producers that each send 50,000 numbers through a channel to a consumer of their own (one machine with 16 cores, shared with other work): with almost no work per message, 0.22 s on one thread of Tokio and 0.72 s on 16; with 2,000 rounds of arithmetic per message, 3.2 s on one thread, 1.6 s on 2, 1.1 s on 4, 0.76 s on 8, and 0.83 s on 16. Node needs 2.25 s for the first, with `i64` as `BigInt`. A table for each scheduler, or locks for each channel, are the ways to make the first faster when a program needs it.

### What leaving out the linker costs
`0027` expected an ordinary ELF file from libwild. The image after `asterion-start` differs from one in these ways:
- **No names for tools.** `perf`, `gdb`, and `lldb` see one executable whose code they cannot name: the image is mapped from the end of the file and has no symbols or debug information. A profile shows addresses in an anonymous mapping.
- **No positions in machine traces.** A panic of the program prints the position that the compiler put into the message, as on JavaScript, so `[MODE-26]` is kept. But a crash in the runtime library, or a stack overflow, cannot say which function of the program it was in, because the runtime library has no table from addresses to functions.
- **Start time.** Each start reads the trailer, maps the image, fills in the table and the addresses, and changes the protection of the code: one `mmap` and one `mprotect`, plus a loop over those addresses. For the programs of the tests this is far below a millisecond; it grows with the number of those addresses, not the size of the code.
- **Memory shared between processes.** The image is a private mapping that the start writes to (the table and those addresses), so the pages it writes are copied for each process. The code pages are not written, so they stay shared. An ELF file would share its data pages until written, too, so the difference is the pages of the table and of those addresses.
- **Writable, then executable memory.** The pages of the code are first writable and then executable. A few hardened systems (SELinux with `execmod` refused, PaX `MPROTECT`) forbid that.
- **No other tools on the file.** `strip`, `objdump`, `readelf`, and signing tools see only `asterion-start`; something that rewrites the file can drop the image. Only Linux on x86-64 is done; each further system needs its own loader.
- **No foreign code yet.** Calling C libraries from a native program needs a linker in any case; the loader can only open them with `dlopen` at the start, which a static musl executable does not support.

### Ways out
1. **The owner allows MPL-2.0 in `compiler/deny.toml`.** MPL-2.0 works file by file: it asks that changes to the files of `colored` stay under MPL-2.0, and nothing more of the code around it. `asterion` would then link with libwild as `0027` planned, after the move to a Rust that libwild 0.10 needs. This is the smallest change of code and gives an ordinary ELF file. It is a decision about licences, so it is not ours to take.
2. **A small ELF writer of our own.** The image already has everything except the ELF headers: build the runtime library once as an object file instead of an executable, and have `asterion` put the code of the program and the runtime library into one static ELF file with program headers, a symbol table, and, later, line information. Because the image calls the runtime library through a table and refers to itself by distances, this is mostly writing headers and copying sections, not general linking: some hundreds of lines in a crate of its own, no new dependency. It also gives names to `perf` and debuggers.
3. **Ship `ld.lld` beside `asterion`.** It links anything, including C libraries, but it is a binary of about 50 MB for each platform, and it brings what `0027` wanted to avoid: an outside tool, its versions, and its messages.

**Recommendation.** Keep the image for now: it works, needs no dependency, and costs little at the start. When names for tools or foreign code are needed, ask the owner about MPL-2.0 first, because that is the cheapest way to an ordinary ELF file; if MPL-2.0 is not allowed, write the small ELF writer (2), which keeps the compiler free of outside tools. Shipping `ld.lld` (3) is the last choice, for when foreign C libraries must be linked and neither of the others can.

### What a caught panic costs
`catch_panic` (used by `assert_panics`) runs its function on a stack of its own. A panic in it switches back out of that stack, and the stack is thrown away without running anything on it. That is sound, because nothing is dropped on it and no `defer` code runs on a panic, but it means that the objects the abandoned code owned are never let go of: they leak. JavaScript has a collector, so nothing leaks there. This is a real difference between the targets. The program goes on and its output is the same; only the memory differs.

The check for objects left alive at the end of a program or a test therefore cannot be exact after a caught panic. Once a panic was caught, the check prints a note ("a panic was caught, so N objects that it left are not counted") and does not fail. A program that never catches a panic is checked as before. A panic that nothing catches still ends the process. Running out of stack inside the caught code is caught as well, but the caught code has a stack of 64 MiB, less than the 1 GiB of the program. Fibers of a `handle` that the abandoned code had started leak with their stacks.

## Reconsider if
- libwild drops `colored` or makes it optional: then real linking with libwild is a small change of the last step.
- Programs need debuggers or profilers with names, or C libraries: then take one of the ways out above.
