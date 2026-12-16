# 0005 — Parser and Formatter

**Date:** 2026-12-16

## Context
Milestone 1 needs a syntax tree that keeps every space and comment, tests with random code, and a first command that changes files.

## Choice
| Library | Used by | Why |
|---|---|---|
| `rowan` | `asterion-syntax` | A tree that keeps the whole text, also for code with errors. Made for rust-analyzer |
| `proptest` | Tests | Random programs for `[TST-06]` |

- `rustc-hash` goes back to version 1, because `rowan` uses that version and we allow only one version of each package.
- **The formatter checks itself.** It reads its own output again. If anything but spacing and separators changed, it leaves the file alone and reports a bug.
- **`xtask` depends on `asterion-syntax`**, so that the code in `design/` is checked by the real parser.
- **`asterion fmt` reads files itself** until `asterion-db` exists (M2). Only `disk.rs` in `asterion-cli` may do so.

## Effect on the ratchets
- "third-party packages" rises from 41 to 54.
- "suppressed clippy::disallowed_methods" rises from 1 to 3: `disk.rs`, and the tests of `asterion fmt`.
- "suppressed clippy::as_conversions" rises from 0 to 1: turning the kind of a token into the number that `rowan` stores.

## Known problem
The parser reads about 0.4 million lines per second on one core. The goal of M1 was 1 million. About two thirds of the time is spent building the `rowan` tree.

## Reconsider if
Parsing becomes a noticeable part of a build. Only `asterion-syntax` uses `rowan` directly, so our own tree could replace it.
