# 0061 - `asterion dev` for Native Programs, and Signals with `signal-hook`

**Date:** 2026-12-22

## Context
`asterion dev` served pages only. For a service, there was `asterion run --watch`, which nobody looks for beside `dev`. It ended the old program before it built the next one, so a service did not answer during each build, or as long as the code had a mistake. The program could not read the keyboard, and Ctrl-C gave the terminal back while the program was still ending.

## Choice
- **`asterion dev` is the one command for what goes on running** (`[CMD-08]`), and `asterion run --watch` is gone. `--watch` stays for `check` and `test`, which answer a question and end: there, clearing the terminal and starting the whole command again is right.
- **The program is built in the process of `asterion dev`**, which keeps the standard library in memory, and runs from memory as with `asterion run`. The old one is only ended when the next one is there. `http.serve` of a small service answers again after about 0.02 s.
- **The terminal is not cleared.** The output of a service is a log, and the lines before the change are often the reason for the change.
- **The program is in the process group of the terminal**, if there is one, so it can read the keyboard, and Ctrl-C and Ctrl-\ reach it as with `asterion run`. Its parent, which ends it when `asterion dev` is gone (decision 0033), is in a group of its own and gives it `/dev/tty` as its input.
- **`asterion dev` ends after the program**, by the same signal. For that, it has to notice Ctrl-C at any moment, also during a build. The compiler has no unsafe code (`unsafe_code = "forbid"`), and neither the standard library of Rust nor `rustix` can wait for a signal without it. `signal-hook` can. It is the usual crate for this, has the licenses MIT and Apache 2.0, and brings only `signal-hook-registry`. `third-party packages` in `ratchet.toml` goes from 88 to 90.

- **The clock is read in one place**, `tools/watch/clock.rs` of `asterion-cli`, to say how long a build took and to know when to look at the files again. Clippy refuses `Instant` everywhere, and only the command line may read the clock (`[STD-12]`), so this file is the exception: `suppressed clippy::disallowed_types` in `ratchet.toml` goes from 1 to 2. Nothing that is built depends on it.

## What we did not choose
- **Ending at once on Ctrl-C, without `signal-hook`.** Nothing would stay behind, because the parent of the program ends it. But the prompt of the shell would come before the last lines of the program, and a `defer` that writes a file would still run when the next command starts.
- **Handing the terminal over to the program**, as a shell does. `asterion dev` would have to take it back after each end, and block another signal for that.
- **A watcher of the system** (`inotify`). A look at all files takes 0.2 ms for `examples/notes_api`, so 20 looks a second cost less than one percent of one core, and it works on every system.
- **Starting the new service before the old one has ended.** Both would listen at one port, and both would write into the same files.

## Reconsider if
- A package has thousands of files, for which many looks a second are too much.
- `http.serve` finishes its requests after `SIGTERM`: an open stream would then hold up every start for up to 5 seconds.
