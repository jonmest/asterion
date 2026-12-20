# `asterion-runtime`

`asterion-runtime` is the runtime library and start program of the native target. It is the
first part of every native executable, followed by the compiled program image.

It is its own Cargo workspace because it is built for a different target than the compiler
(`x86_64-unknown-linux-musl`, producing static executables), and because it does things the
compiler is not allowed to do: it uses `unsafe` code, reads and writes files and the terminal,
and ends the process. `just runtime` builds it as `asterion-start` and copies it next to the
compiler in `target/debug` and `target/release`.

The crate is not linked into compiled code. The code generator appends the program image to a
copy of this executable; when the executable starts, this runtime finds and runs that image.

## How a native program starts

1. `main` calls `start::run`.
2. `load.rs` reads the trailer at the end of `/proc/self/exe`, maps the image privately into
   memory, copies the table of runtime functions into the image, adds the image base to every
   listed fixup, and makes the code pages executable.
3. `start.rs` runs the code that computes values outside functions, then `main` or the test
   runner, on a thread with a guarded stack.
4. A normal end returns the program's exit code. A failure is printed. If object checking is on,
   live objects at the end are reported and the exit code is failure.
5. `tests.rs` runs each test in a child process, so a panic or a failed check ends only that test.
   Output matches the JavaScript test runner.

## What the runtime provides

- **Object memory (`objects.rs`, `arrays.rs`, `lists.rs`, `text/`, `values.rs`).** It allocates
  objects in the layout from `asterion-abi`, changes reference counts, frees objects and their
  fields, handles shared counts with atomic operations, and implements arrays, lists, text, and
  system-effect result values.
- **Numbers (`numbers/`).** Text output, parsing, conversions, overflow reporting, floating-point
  operations not done by a machine instruction, and the same rules as the JavaScript target.
- **Exports (`exports.rs`, `table.rs`).** One function for each line of
  `asterion-abi`'s `with_runtime_functions!`. The table macro generates the function table from
  that same list, so a missing or differently shaped export does not compile.
- **Fibers and tasks (`fibers.rs`, `tasks/`).** Stacks of their own for handlers that pause and
  resume and for catching panics; scopes, spawning, waiting, cancellation, timers, channels,
  publishers, locks, and scheduler turns for waiting code.
- **System effects.** Console input and output, files, clock, random bytes, environment and
  arguments, HTTP client and server, networking, and the error/panic reporting that goes with
  them.
- **Memory safety helpers.** `memory.rs` is the only place that turns addresses from compiled
  code back into pointers. `stack.rs` turns stack overflow into a runtime panic. `caught.rs`
  implements `catch_panic` on a fiber.

## Heads-up when changing it

- **`unsafe` is allowed here, but tightly.** Use it only when needed, put one unsafe operation
  in each block, and state why the operation is sound. Prefer safe helpers and keep raw pointer
  arithmetic in `memory.rs` and the few low-level modules.
- **Follow the ABI.** Object headers, offsets, shape words, number codes, image header fields,
  and runtime function order come from `asterion-abi`. Changing them means changing the code
  generator too.
- **Runtime `panic` is not Rust panic.** Rust panics are aborted; user-visible failure goes
  through `failure`. `ASTERION_CHECK_OBJECTS=1` checks for objects left alive at the end, and
  `=2` also marks and poisons freed objects so a wrong count is caught as soon as it is used.
- **Caught panics leak.** `catch_panic` abandons a fiber stack without dropping what it owned,
  and the process disables the "objects left alive" check afterward. This is documented in
  decision 0029; do not rely on catching panics in checked code.
- **Task scheduling has dual behavior.** Tests and `async.simulate` need deterministic order,
  while `main` may run tasks on threads. Keep the single-threaded paths deterministic and make
  shared-handler turns explicit.
- **Do not depend on compiler crates except `asterion-abi`.** The runtime is built for the
  program's target, not the compiler's.

## Tests and checks

The runtime itself has no unit-test suite; it is exercised by the compiler's native tests and
conformance programs. Useful commands from the repository root:

```text
just runtime
just native-memory
just random-native 1 100
```

With the runtime built, run the native tests through `asterion-cli` or the whole suite with
`just check`. The runtime alone is formatted and linted for its musl target by `just fmt`, `just
lint`, and `just test`.
