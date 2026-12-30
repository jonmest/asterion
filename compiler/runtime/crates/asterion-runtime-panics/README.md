# `asterion-runtime-panics`

Panics and failures of programs of the native target (decisions 0029 and 0030). It uses
`asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-fibers`,
`corosensei`, and `libc`.

## What is in it

- **`failure.rs`.** How a program ends when something goes wrong: `panic` writes the message (or
  sends it to the test runner, `report_to`), stops in a debugger (`stop_with`, PRG-76), and then ends the process with 101, or, if a task runs,
  leaves that task so that the others run their deferred code first (`go_on`); `raise` gives
  the message back as text instead while a `catch_panic` is active, so that compiled code unwinds
  with the stop signal `PANICKED`; `failed` reads the failure that ended `main` or a test; and the
  check of objects at the end (`checks_objects`, `objects_left`, `objects_made`). `run_tests` and `in_tests` say
  whether the program runs its tests. The start program installs `panic` and `panic_from_signal`
  as the upward calls of `asterion-runtime-objects`.
- **`limit.rs`.** The alarm that ends a program 5 seconds after its first panic (EFF-35).
- **`caught.rs`.** `catch_panic` (MOD-30): the code runs on a fiber of 64 MiB. A panic that can give
  back its message unwinds to it; one that cannot, such as running out of stack or a panic deep
  inside the runtime library, switches out of the fiber, which is thrown away without running
  anything on it. What that code owned leaks (`thrown_away` counts these, and the check of objects
  at the end then prints a note instead of failing). `catch` gives back `Ended`: `Panicked` with
  `Some(message)`, or `Other` with `None` or a stop signal that goes on. It knows nothing of tasks:
  after `Panicked`, its export puts back how much deferred code the task ran when the call began.
- **`console.rs`.** Standard output, which a panic must write out before the process ends. Text that
  cannot be written gives `Lost`: the caller stops the program (PRG-11), and `failure::end` does not
  end it with 0.
- **`requests.rs`.** Panics that ended a request or a call of a server (PRG-100): `raise` keeps them
  here, and the program takes them for its log. Those that nobody took are written when the program ends.
- **`notes.rs`.** What the runtime library itself writes to the standard error, as text or as JSON like
  the log of the program: why the program ends, and that texts were lost. Everything else goes through the
  `Notices` of `asterion-runtime-io`.
- **`trace.rs`.** Writes a panic with its calls, and gives the same lines for the calls of a task and
  of a failure that ends a test. `listing.rs` shortens long lists.

## What callers rely on

- `active` says whether a panic of the code that runs now is caught; the functions of the runtime
  library that panic on purpose ask it, through `raise`, and give back the message when it is.
- The list of open calls of `catch_panic` belongs to a thread; only tests call `catch_panic`, and
  their tasks run on the thread of the test.

## Tests

From `compiler/runtime`: `cargo test -p asterion-runtime-panics --target x86_64-unknown-linux-musl`.
The tests of `caught.rs` call `failure::panic` directly and need no upward call installed.
