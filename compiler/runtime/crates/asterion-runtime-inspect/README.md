# `asterion-runtime-inspect`

Looking into a running native program (PRG-55, decision 0045). It uses `asterion-runtime-panics` and
`asterion-runtime-tasks`, and has no `unsafe` code.

## What is in it

- **`tasks.rs`.** The text about what every task does, for `SIGQUIT`. `asterion-runtime-tasks` gives
  the tasks (`all_tasks`), and `trace.rs` of `asterion-runtime-panics` the lines of their calls.

## Tests

From `compiler/runtime`: `cargo test -p asterion-runtime-inspect --target x86_64-unknown-linux-musl`.
The programs that look into themselves are tested from `compiler/` with
`cargo nextest run -p asterion-cli inspect`.
