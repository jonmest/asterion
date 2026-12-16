# 0002 — Third-Party Libraries

**Date:** 2026-12-16

## Context
Every dependency saves work, and adds build time, updates, and code that we do not control.

## Choice
The libraries in section 6 of `plan/implementation-plan.md`, each added in the milestone that first needs it. M0 adds:

| Library | Used by | Why |
|---|---|---|
| `rustc-hash` | `asterion-span` | Fast hashing for `UnorderedMap` |
| `text-size` | `asterion-span` | Positions in text. `rowan` uses the same type, so nothing has to be converted |
| `serde_json` | `asterion-render`, `xtask` | JSON output, reading `cargo metadata` |
| `clap` | `asterion-cli` | Command line, without its macros and colors |
| `toml` | `xtask` | Reading `layers.toml` and `ratchet.toml` |
| `insta` | Tests | Snapshots |

`compiler/ratchet.toml` counts all packages, including indirect ones, so growth is visible.

## Reconsider if
A library stops being maintained, or we use so little of it that our own code would be shorter.
