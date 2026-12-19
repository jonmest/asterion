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
- Later, for tasks (`0027`): `corosensei` `=0.3.4` and `tokio` `=1.54.2` in the runtime library. They are in its own workspace, so they do not change the dependencies of the compiler.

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

## Costs
- Cranelift needs other versions of `hashbrown` and `rustc-hash` than `rowan` does, which the check of dependencies refuses. Every version of Cranelift since 0.112 does. `compiler/deny.toml` therefore skips the two versions that `rowan` needs, and the version of `hashbrown` that `gimli` needs inside Cranelift. That is a change of a check, which a person has to approve.
- A program is not an ordinary ELF file: tools such as `perf` and debuggers do not see the names of its functions. A debug mode can write a map for `perf` later.
- The program needs memory that it may first write and then run, which a few hardened systems forbid.
- The limit of third-party packages in `compiler/ratchet.toml` goes up by the crates of Cranelift: from 61 to 87.

## Reconsider if
- libwild drops `colored` or makes it optional: then real linking with libwild is a small change of the last step.
- Programs need debuggers or profilers with names: then write a symbol map, or link with libwild.
