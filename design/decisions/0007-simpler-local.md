# 0007 — A Simpler `local`

**Date:** 2026-12-16

## Context
`local` stops a program from keeping something that ends, such as a database transaction. Lists could contain `local` values, so every function of every collection had to promise not to keep its arguments. We noticed when we wrote a list and a map in Asterion: `local` was on almost every parameter.

## Choice
1. **Nothing contains a `local` value.** It is used directly, or passed to a function that does not keep it (`[MODE-05]`).
2. **Functions passed as arguments are `local` without saying so.** The rare function that keeps one writes `kept` (`[MODE-41]`). Swift does the same, with the word `@escaping`.

```ml
fn map[A, B, E](items: local List[A], change: local fn(local A) -> B does E) -> List[B] does E   // before
fn map[A, B, E](items: List[A], change: fn(A) -> B does E) -> List[B] does E                     // now
```

## What else became unnecessary
Four rules, `copy`, `Slice`, and `local` results. They are in `later/local-containers.md`.

## Costs
- There are no lists of transactions, and a function cannot return a `local` value.
- `local` protects the value itself, not what is inside. Types that need this should be `opaque`.
- `kept` is a new reserved word.

## Reconsider if
Programs often need to collect things that end.
