# 0132 — Numbers as Text Without Detours

**Date:** 2026-12-31

**Status:** decided. It changes no rule: every text and every number is the same as before.

## Context
Making the text of an `f64` took 1,000 to 1,400 ns, and Go needs 170 to 220. `to_fixed(2)` took 1,660 and `round(places: 2)` 2,560. All three made texts only to take them apart again: `round` wrote the number, cut the digits out, rounded them as an array of characters, put them together, and read the result.

## Choice
**The text of an `f64` is written once, on the stack.** Rust finds the shortest digits (`{:e}`). A small reader takes them as Rust writes them, and we place the point by our rules. No part gets a text of its own.

JavaScript takes the even digit where a number is exactly in the middle between two texts of the same length, and Rust the larger one. We asked Rust a second time for every number whose last digit is odd. Now we ask only if the number can be in the middle at all: its last binary digit then stands for the same power of two as the 5 behind the text. That is one comparison, and nearly no number passes it.

An `f32` begins with one digit less than its shortest text has, and not with one digit. The comment at `shortest_single` says why no shorter one can be right.

**`to_fixed` and `round` calculate where that is certain, and look at the digits otherwise.** They round the digits that the text of a number shows, so `1.005` with two places is `1.01`. A calculation says the same if the product with the power of ten is not close to the middle between two whole numbers:

1. The digits of the text are at most half of the last bit away from the number, a part of 2^-53 of it. Otherwise they would not give it back.
2. The product is rounded once, which is the same part again. The power of ten is exact, up to 10^22 for an `f64` and 10^10 for an `f32`.
3. So the product and the digits with their point moved differ by less than 2^-51 of the product. If the middle is further away than that, both are on the same side of it, and the whole number is the same.
4. The steps after the product are exact, because the product is below 2^50. `round` divides two exact numbers, so its result is the nearest one to the rounded digits, which is what reading their text gives.

For an `f32`, the same holds with 24 bits in place of 53. Where it is not certain, it goes the old way.

**Whole numbers are read in one pass.** The function of the runtime gives 0 for a text that is no number of the type. Only for a 0 does the library ask what was wrong.

## What we looked at
- **The crate `ryu-js`** (Apache-2.0 or BSL-1.0) writes an `f64` exactly as JavaScript does, in 30 to 61 ns, where ours takes 164 to 199 (the function alone, on the same busy machine). It would be one more dependency for something that is now about as fast as in Go. If a program ever spends its time here, it is the next step, and changes one file.
- **Rounding the product only, as `Math.round(x * 100) / 100` does.** It takes 4 ns in Go, and gives `1.00` for `1.005`. We promise the digits that people see.

## How we know that it is the same
- 45 million numbers of each of five kinds against the code from before: any bits, short binary fractions, large whole numbers, and numbers with two places, and around each power of two. The same for 11 million of each of three kinds of `f32`. No difference.
- `to_fixed` and `round` for 150,000 numbers that are at most four steps away from a middle, against `decimal` of Python with the digits of the text. No difference, in native programs and in Node.

## What it gives
ns for each, the least of two runs in turns with Go on a busy machine:

| | Before | Now | Go |
|---|---|---|---|
| `f64` as text, 17 digits | 1,372 | 325 | 203 |
| `f64` as text, a price | 1,018 | 304 | 162 |
| `to_fixed(2)` | 1,664 | 385 | 267 |
| `round(places: 2)` | 2,563 | 78 | 5, not exact |
| `i64.parse` | 44 to 79 | 49 | 25 |
| `i64.parse_base(16)` | 533 | 212 | 30 |

In a page, `round` takes 360 ns and not 2,450, `to_fixed` 930 and not 2,380, and the others what they took before.
