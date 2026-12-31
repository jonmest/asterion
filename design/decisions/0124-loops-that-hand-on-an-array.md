# 0124 — Loops That Hand On an Array

**Date:** 2026-12-31

**Status:** decided. It is only about the native target.

## Context
`numbers.map(f).filter(g).sum()` over a million `i64` takes about 30 times as long as one loop by hand. Each step makes a whole array that is read once.

What an element of `numbers.map(fn(n) n * 3)` costs, on a busy machine:

| Elements | in the program | in the system |
|---|---|---|
| 1,000 | 13.8 ns | 0 |
| 30,000 | 12.6 ns | 0 |
| 300,000 | 12.2 ns | 4.5 ns |
| 1,000,000 | 15.0 ns | 5.6 ns |

- **The call that adds an element** is the largest part, at every size: about 88 of 97 instructions. It will be written into compiled code when arrays have packed elements (decision 0121).
- **Fresh pages** come second. An array of a million elements needs 8 bytes for each, and the system handed out 12.4: the smaller blocks while the array grows are the rest.
- The counts of the elements cost nothing here, because these are numbers.

## An array gets its room before the loop
If a loop adds one element in each round, and it is known before the loop how many rounds it has, the array gets its room at once (`room.rs` of `asterion-mir-simplify`). It is a rule about loops, and knows no function of the library. `map`, `to_array`, and `Array.repeat` fit it, over an array and over every range, and so does a loop that a person writes with `push`. `zip` and `enumerate` went through a range of positions with a closure. They are plain loops now, which also saves the range.

It does not fit `filter`, whose length nobody knows, and not yet maps and sets.

A loop can end early, so an array gets room for at most 16 million elements in advance (128 MiB, which take no memory before somebody writes there). A larger one grows as before.

| `numbers.map(fn(n) n * 3)` | before | after |
|---|---|---|
| Bytes from the system for each element, 300,000 | 8.4 | 0.4 |
| Bytes from the system for each element, 1,000,000 | 12.4 | 8.0 |
| Most memory of the program, 1,000,000 | 23.7 MB | 21.2 MB |
