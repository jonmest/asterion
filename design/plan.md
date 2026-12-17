# Plan

The goal is to find out soon whether the language is good. That takes programs, not more rules.

## Done
1. Reading code: parser, formatter, `asterion fmt`.
2. Understanding code: what each name refers to, and the type of everything. Names for several effects, traits, arrays, and loops are not supported yet.

## Next
Each step ends with something to try.

| Step | Result |
|---|---|
| 1. Core and JavaScript, and `asterion test` | The first tests run |
| 2. Records, `match`, closures, and patterns for lists | Programs with their own types run |
| 3. Basic effects: `effect`, `handle`, `resume`, `Fail`, `try`, and `?` work. Missing: `defer` and `asterion run` | The idea that makes Asterion different can be tried |
| 4. Loops, arrays, text with `${...}`, traits | Programs of a few hundred lines |
| 5. A program of that size, written in Asterion | We learn what is annoying, and change it |

Machine code comes after JavaScript (`decisions/0010-javascript-first.md`).

## Then
We decide from what we learned. `later/` contains ideas that are already worked out. None of them is promised.
