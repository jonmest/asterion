# 0011 — Crates for Core and JavaScript

**Date:** 2026-12-16

## Context
JavaScript is the first target (`0010-javascript-first.md`). It needs Core, a way to get there from checked code, and a way to turn it into JavaScript. A new crate needs a decision record.

## Choice
| Crate | Job | May use |
|---|---|---|
| `asterion-core` | Core itself (`[ARC-08]`) | `asterion-span` |
| `asterion-compile` | Turns source files into Core | `asterion-core`, and the crates that read and check code |
| `asterion-js` | Turns Core into JavaScript | `asterion-core`, `asterion-span` |

`asterion-js` cannot use the checker or the syntax tree. A target therefore depends only on Core, and another target can be added without changing the steps before it. `compiler/layers.toml` enforces this.

The first programs that run are tests, with `asterion test`. A test shows a result without any effects (`[MOD-23]`), while `asterion run` can show nothing before `Console` works. The JavaScript runs with Node.

## What we did not choose
- **One crate for all three:** Nothing would stop the JavaScript part from using the checker.
- **`asterion run` first:** `main` could only calculate something and throw it away.

## Costs
- Core repeats a few types, such as the kinds of numbers, because it does not use the crates before it.
- `asterion test` needs Node.

## Reconsider if
Two of the crates always change together.
