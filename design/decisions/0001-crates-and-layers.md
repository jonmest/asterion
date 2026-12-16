# 0001 — Crates and Layers

**Date:** 2026-12-16

## Context
Compilers tend to grow into one large tangle. Cutting them apart later is expensive.

## Options
1. One crate with modules. The simplest start, but nothing stops any module from using any other.
2. Many small crates with a checked list of allowed dependencies. More files, and some types have to move to lower layers.

## Choice
Option 2, with the crates of `engineering/01-workspace.md`. `compiler/layers.toml` lists what each crate may use, and `cargo xtask check` enforces it. Crates are created only when a milestone needs them.

## Reconsider if
Two crates always change together, or build times grow because of the split.
