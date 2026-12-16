# 0004 — Lints and Debugging

**Date:** 2026-12-16

## Context
Projects have rules of their own that types cannot express. Finding bugs in running programs is hard when they depend on time, the network, and the order of tasks.

## Choice
- **Lints** are patterns with types in the manifest (`[TOL-01]`). Lints written in Asterion would be more powerful, but need a stable API for the compiler's syntax tree. They wait until after version 1.0.
- **Recording and replaying** (`[TOL-06]`, `[TOL-07]`) uses the fact that effects are the only way in. It covers whole programs. Recording a single request of a server would be more useful in production, but needs a way to store the values that its task started with. It is not designed yet.
- **`trace`** prints from pure code, and release builds reject it.

## Effect on the ratchets
The new rules raise "rules without a test" by eight until their milestones are implemented.

## Reconsider if
Projects need lints that patterns cannot express, or recordings become too large to be useful.
