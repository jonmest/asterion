# 0047 — Running Other Programs

**Date:** 2026-12-22

## Context
A tool that asks `git`, a service that calls `ffmpeg`, and a script around other scripts had no way to run them. What usually goes wrong there is a shell that reads a file name as a command, two pipes that wait for each other, and programs that go on running when the one that started them is long gone.

## Choice
- **One system effect, `Processes`, in `std/process`** (`[PRG-60]`), so that the row of `main`, `asterion audit`, and `build.json` say with one name that a program can start others. `run` and `start` are not two effects, as `Http` and `HttpParts` are, because `process.answered` handles all of it for tests.
- **Arguments are a list, and there is no function for a shell.** Who wants one writes `process.command("sh", ["-c", script])` and sees what it is.
- **`run` is an operation of the runtime library** and not code around `start`. It reads both outputs at once, which code in Asterion could do only with tasks, and so with `Async` in the row of every caller.
- **Every program gets a session of its own** (`setsid`). It is a process group, so one signal reaches everything in it. A group alone would be enough for that, but a program in a group in the background that asks at the terminal is stopped by the system and never goes on. Without a terminal it fails, and says so.
- **What a program leaves running is stopped when it ends.** Otherwise `run` would either wait for it, because it holds the output open, or leave it behind.
- **`std::process` on a thread for each program, and not `tokio::process`.** The thread starts the program, waits for it, and clears up. This is why:
  - The system can tell a program that the *thread* that started it is gone (`PR_SET_PDEATHSIG`), which is the only help when this program is ended by `SIGKILL`. Threads of Tokio come and go while the program runs.
  - The thread learns that the program ended before it asks how (`WNOWAIT`), so the number of the group still belongs to it when the rest of the group gets its signal.
  - All is gone also when the threads of Tokio are busy or stopped, as in a panic.
  - The feature `process` of Tokio would bring `signal-hook-registry` as a new package. This way there is none.

  The input and the outputs are pipes of Tokio, which the feature `net` has already.
- **The signals that this program blocks are let through again** between `fork` and `exec`, as its threads block Ctrl-C and `SIGTERM` to wait for them. In the same place, every open file from the third on is marked to be closed (`close_range`). Rust does this for its own files, but not for those of C libraries, or those that somebody left open in this program.

## Costs
- A thread with a small stack for each program that runs.
- `fork` and `exec` instead of `posix_spawn`, which is slower in a program with much memory.
- No program can ask a person at the terminal, so an editor cannot be started. Nothing needs it yet.

## What we did not choose
- **Pipes between programs.** The output of one is the input of the next, as values. For more than memory holds, `start` both and copy in parts.
- **A `kill` with a choice of the signal.** `stop` is what everybody needs. A program that reads another signal can be sent one with the program `kill`.
