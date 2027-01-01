# `asterion-runtime`

`asterion-runtime` is the runtime library and start program of the native target. It is the
first part of every native executable, followed by the compiled program image.

It is its own Cargo workspace because it is built for a different target than the compiler
(`x86_64-unknown-linux-musl` or `aarch64-unknown-linux-musl`, producing static executables), and because it does things the
compiler is not allowed to do: it uses `unsafe` code, reads and writes files and the terminal,
and ends the process. `just runtime` builds it twice and copies each next to the compiler in
`target/debug` and `target/release`, and `just install` next to the installed `asterion`:

- `asterion-start`, with the feature `full` (the default): TLS and HTTP/2, brotli and zstd,
  regular expressions, the client of Postgres, and SQLite.
- `asterion-start-plain`, built with `--no-default-features`: without them, about half the size.
  `asterion build --target native` takes it for a program that needs none of them, as
  `build/native/starts.rs` of `asterion-cli` says. `ASTERION_RUNTIME` names one file for every program
  instead.

`just runtime-kafka` builds it once more. Nobody else needs that, and it takes minutes the first
time, because it compiles `librdkafka` and OpenSSL, which are C:

- `asterion-start-kafka`, with the feature `kafka`: `asterion-start` and the client of Kafka, for a
  program that can perform an operation of `KafkaClient` (decision 0036).

There are three and no more. Something new that not every program needs goes into the full one.

The functions that copy, fill, and compare memory are C++ of LLVM, and need `clang++` (decision 0133).

The release start programs are static PIE on x86-64, and their relative relocations are packed into
`DT_RELR` (`-z pack-relative-relocs`) so that a start does not walk a table of 24-byte entries.
They have no `.eh_frame_hdr`, and their C and C++ have no unwind tables: a native panic aborts, and
its calls come from frame pointers. C and C++ go into sections of their own, so the linker leaves out
what nothing calls.

SQLite, `ring`, and ML-KEM are C as well, but need nothing besides the C compiler of this computer: the
headers of musl that they need are in `musl/`.

`with-musl.sh` runs a command in which such C can be compiled: it gets the headers of musl and
makes a compiler that finds them, and makes our changes to `librdkafka` (`patches/`), each in a file
with the name of the one that it changes. It needs
`clang`, `curl`, `ar`, `tar`, `xz`, `perl`, `make`, and `patch`.
`just runtime-kafka linux-arm64` builds it for the other machine.

`just runtime-for linux-arm64` (or `linux-x64`) builds the same two for the other machine, with the
name of the machine at the end of their names (decision 0031).

The runtime library is not linked into compiled code. The code generator appends the program
image to a copy of this executable; when the executable starts, this runtime finds and runs that
image.

## The crates

The workspace is the start program on top of sixteen crates in layers (decision 0030), and a tool for tests, `asterion-steps`. A crate uses
only the crates below it, as `compiler/layers.toml` says, and each has a README of its own.

```text
asterion-runtime (asterion-start)   the start, the table of exports, Ctrl-C        libc
asterion-runtime-grpc               servers and calls of gRPC                      h2, tokio
asterion-runtime-http               web servers and the client                     hyper, rustls, tokio
asterion-runtime-inspect            what tasks do, profiles, numbers               flate2, tokio
asterion-runtime-compress           making bytes smaller and back                  flate2, brotli, ruzstd
asterion-runtime-postgres           the client of Postgres                         postgres-protocol, rustls, tokio
asterion-runtime-sqlite             SQLite                                         rusqlite (SQLite), tokio
asterion-runtime-database           what all databases have in common              tokio
asterion-runtime-kafka              the client of Kafka                            rdkafka (librdkafka), tokio
asterion-runtime-io                 files, the network, the reactor, the machine   tokio, libc
asterion-runtime-memory             copying, filling, and comparing memory         LLVM libc (C++)
asterion-runtime-mlkem              ML-KEM for the keys of TLS                     mlkem-native (C)
asterion-runtime-tasks              schedulers, scopes, channels, locks, park      tokio
asterion-runtime-panics             panics, catch_panic, standard output           corosensei, libc
asterion-runtime-fibers             fibers, their stacks, calls of compiled code   corosensei, libc
asterion-runtime-values             text, numbers, arrays, lists, handlers
asterion-runtime-objects            memory, counts, the allocator, upward calls    libc
```

`asterion-abi` is under all of them. The lowest crates cannot call the ones above, so the few
calls that go up (a panic, the calls of a sampled object, and the freeing of an object that the tasks own) are function pointers that the start
installs first (`upward.rs` of `asterion-runtime-objects`). All crates share the profile of the
root manifest (fat LTO, one codegen unit, `panic = "abort"`), so the crates cost nothing at run
time.

## How a native program starts

1. On x86-64, `processor.rs` asks the processor for what compiled code needs, before the start of musl
   (decision 0122). `build.rs` makes it the entry of the program.
2. `main.rs` installs the allocator of `asterion-runtime-objects` as the global allocator and
   calls `start::run`, which installs the upward calls first.
3. `load.rs` reads the trailer at the end of `/proc/self/exe`, checks the trailer and the header of the
   image (magic, sizes, page alignment, ranges of all parts, and every fixup and test target), maps
   the image privately into memory, copies the table of runtime functions (`table.rs`) into the
   image, adds the image base to every listed fixup, and makes the code pages executable. In a
   program for a debugger, the system has already mapped the image, and `load.rs` only fills it in.
4. A program with `main` starts the thread that waits for Ctrl-C, `SIGTERM`, `SIGHUP`, and `SIGQUIT`
   (`stopping.rs`).
5. `start.rs` runs the code that computes values outside functions, then `main` or the test
   runner, on a thread with a guarded stack.
6. A normal end returns the program's exit code. A failure is printed. If object checking is on,
   live objects at the end are reported and the exit code is failure.
7. `tests.rs` runs each test in a child process (`tests/running.rs`), so a panic or a failed check
   ends only that test, and a thread of the child ends it when its time is up. Output matches the
   JavaScript test runner.
   `coverage.rs` notes what the tests reach, if `asterion test --coverage` asks for it.

## Where to change what

- **A new function that compiled code calls.** A line in `with_runtime_functions!` of
  `asterion-abi`, and the function in the file of `src/exports/` for the crate that does the work
  (or in `exports.rs` of `asterion-runtime-tasks` for `Async`). The table macro generates the
  table from the same list, so a missing or differently shaped export does not compile. It also gets
  a line in `border.txt`, under its kind, and arguments for its usual case in `src/border/usual.rs`.
  Before that: does the compiler know something that the function would ask (decision 0127)?
- **Objects, counts, and memory.** `asterion-runtime-objects`. `memory.rs` is the only place that
  turns addresses from compiled code back into pointers.
- **Text, numbers, arrays, and lists.** `asterion-runtime-values`, with the same rules as the
  JavaScript target.
- **Handlers that go on after `resume`** (`rests.rs`, and `fibers.rs` where one is inside of another), **and running out of stack.** `asterion-runtime-fibers`.
- **Panics and `catch_panic`.** `asterion-runtime-panics`.
- **Tasks.** `asterion-runtime-tasks`.
- **Files, the network, the clock, input, arguments, random bytes.** `asterion-runtime-io`.
- **The web.** `asterion-runtime-http`.
- **Databases.** `asterion-runtime-database`, and for one of them `asterion-runtime-postgres` or
  `asterion-runtime-sqlite`.
- **gRPC.** `asterion-runtime-grpc`.
- **Looking into a running program.** `asterion-runtime-inspect`.
- **Kafka.** `asterion-runtime-kafka`.

## Heads-up when changing it

- **`unsafe` is allowed here, but tightly.** Use it only when needed, put one unsafe operation
  in each block, and state why the operation is sound. `asterion-runtime-tasks` has none and
  forbids it.
- **Follow the ABI.** Object headers, offsets, shape words, number codes, image header fields,
  and runtime function order come from `asterion-abi`. Changing them means changing the code
  generator too. `asterion build` refuses a start program whose list of functions or form of the
  image is another one (`StartMark`); for a change that these do not show, raise the number in
  `IMAGE_MAGIC`.
- **Runtime `panic` is not Rust panic.** Rust panics are aborted; user-visible failure goes
  through `failure`. `ASTERION_CHECK_OBJECTS=1` checks for objects left alive at the end, and
  `=2` also marks and poisons freed objects so a wrong count is caught as soon as it is used.
- **Do not depend on compiler crates except `asterion-abi`.** The runtime is built for the
  program's target, not the compiler's.

## Tests and checks

The crates have unit tests; the runtime as a whole is exercised by the compiler's native tests
and conformance programs. Useful commands from the repository root:

```text
just runtime
just border
just native-memory
just random-native 1 100
```

`just border` counts the instructions of a call of each function that compiled code calls, and
compares them with `border.txt`. After making one faster, `just border-write` writes the new numbers.

From `compiler/runtime`, `cargo test --workspace --target x86_64-unknown-linux-musl` runs the unit
tests of every crate. `just fmt`, `just lint`, and `just test` format, lint, and test the whole
workspace for its musl target, and `cargo xtask check` applies the rules of the compiler's crates
to it as well.
