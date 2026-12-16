# 0008 — No `once`

**Date:** 2026-12-16

## Context
`once` marked functions that may be called only once. Five rules described what happens when such a function is stored, passed on, or used in a closure. Nothing in the language needed them except `resume`.

## Choice
`once` moves to `later/once.md`. Instead, `[EFF-14]` says that `resume` is called at most once, and directly in its handler. The compiler can check that by looking at one handler.

## Costs
- A handler cannot put `resume` into a closure or a variable, so it cannot continue the code later.
- A function such as `transaction` can no longer promise to call its argument only once.
- `once` stays a reserved word.

## Reconsider if
We add tasks. They need functions that are called once but stored first.
