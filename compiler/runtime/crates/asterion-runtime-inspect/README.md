# `asterion-runtime-inspect`

Looking into a running native program (PRG-55 to PRG-57, decision 0045). It uses `asterion-abi`,
`asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-fibers`,
`asterion-runtime-panics`, `asterion-runtime-tasks`, `asterion-runtime-io`, `flate2`, and `tokio`,
and has no `unsafe` code.

## What is in it

- **`tasks.rs`.** The text about what every task does, for `Inspect.tasks()` and for `SIGQUIT`.
  `asterion-runtime-tasks` gives the tasks (`all_tasks`), and `trace.rs` of
  `asterion-runtime-panics` the lines of their calls.
- **`processor.rs`.** `Inspect.processor(time)`: takes the samples out of the threads while it waits.
  The timers, the signal handler, and the room for samples are `threads.rs` and `ring.rs` of
  `asterion-runtime-fibers`.
- **`memory.rs`.** `Inspect.memory()`: what the sampled objects that live stand for. `samples.rs` of
  `asterion-runtime-objects` keeps them.
- **`profile.rs`.** Writes a profile in the format of pprof.
- **`code.rs`.** The places of all code, from the table that only a program that can make a profile
  has (`Header::lines` of `asterion-abi`). Without the table, no object is sampled.
- **`numbers.rs`.** `Inspect.numbers()`. The start program adds the pools of Postgres, which only one
  of the start programs has.

With `ASTERION_CHECK_OBJECTS`, no object is sampled, so the profile of the memory is empty.

## Tests

From `compiler/runtime`: `cargo test -p asterion-runtime-inspect --target x86_64-unknown-linux-musl`.
The programs that look into themselves are tested from `compiler/` with
`cargo nextest run -p asterion-cli inspect`.
