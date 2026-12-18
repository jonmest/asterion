# 0018 — `toml` Reads `asterion.toml`

**Date:** 2026-12-18

## Context
A package says its name and its dependencies in `asterion.toml` (`[PKG-01]`). The command line program has to read that file. Until now it used one library from outside, `clap`.

## Choice
`asterion-cli` uses the crate `toml`. The tools of this repository already use it to read `layers.toml`, so the number of libraries from outside stays the same.

- Only `asterion-cli` reads the file. The compiler crates get the packages as values, and know nothing about TOML or the disk.
- The file is read as a table, and the keys are checked by hand. Every key that no rule describes is an error.

## What we did not choose
- **A reader written by hand.** It would have to get strings, tables, comments, and the places of errors right, for a format that has a specification of its own.
- **Types filled in by `serde`.** That needs its `derive` feature, which is one more library to compile, for a file with two tables.

## Costs
- A mistake in the format is reported with the message of `toml`, which looks different from the messages of the compiler.
- A wrong key is reported with its name, but without its line.

## Reconsider if
- People cannot find a wrong key without the line. `toml` can give the place of each value.
