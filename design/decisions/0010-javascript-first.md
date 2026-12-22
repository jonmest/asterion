# 0010 — JavaScript First, Then Machine Code

**Date:** 2026-12-16

**Status:** Done. Machine code exists, and JavaScript is only for the browser now (`0042-javascript-is-for-the-browser.md`).

## Context
Asterion is a compiled language, with JavaScript and machine code as its two kinds of output. The plan started with an interpreter instead, which is not part of the product.

## Choice
1. Programs become JavaScript first, and machine code after that. There is no interpreter.
2. The target can be swapped: the same program gives the same results on each (`[ARC-18]`).

JavaScript comes first because it can already pause a function and clean up memory. For machine code, we have to build both.

Both targets start from Core, as `[ARC-10]` in `../later/backends.md` says:

```text
checked code  →  Core  →  JavaScript
                       →  machine code
```

## Costs
- Programs need Node or a browser until there is machine code.
- `i64` and `u64` are slower in JavaScript, because they need `BigInt` (`[TYP-05]`).

## Reconsider if
A program cannot give the same results on both targets.
