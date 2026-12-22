# 0058 - Completion in the Shell with `clap_complete`

**Date:** 2026-12-22

## Context
A person who types `asterion test --` and presses Tab gets names of files. Every tool with many options has a file for each shell that says what comes next.

## Choice
- **`asterion completions <shell>`** prints it for bash, zsh, and fish, made by the crate `clap_complete` from the same description of the command line that `clap` reads. So it never differs from what `asterion` accepts. The lines work for both names of the program.
- `clap_complete` belongs to `clap`, comes from the same people with the same license, and needs only `clap`. It adds one package: `third-party packages` in `ratchet.toml` goes from 87 to 88.
- Nothing is installed by itself. The help of the command has the line for the file that each shell reads when it starts.

## What we did not choose
- **Files in the release.** They would have to go to other places on each system, and an old file would stay after an update. The command always fits the `asterion` that prints it.
- **Writing them by hand.** 1500 lines for each shell, which would be wrong after every new option.
- **Other shells.** `clap_complete` has PowerShell and Elvish. `asterion` runs on Linux, where few people use these.

## Reconsider if
- Names of tests or modules should be completed too, which needs a program that answers while a person types.
