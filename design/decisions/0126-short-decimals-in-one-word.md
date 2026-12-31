# 0126 — Short Decimals in One Word

**Date:** 2026-12-31

**Status:** decided. It changes no rule: what a `Decimal` calculates, shows, and compares is the same to the last digit.

## Context
A `Decimal` was always a number of any length: an array of parts with seven digits each, with a sign and the places beside it. `19.99 + 0.5` made five arrays. An addition took about 450 ns, and `parse` about 720. Nearly every amount of money, every rate, and every weight has fewer than 19 digits, and these fit one number of 64 bits.

## Choice
**A `Decimal` with at most 18 digits is one `i64` with its places beside it (`Short`). A longer one is what it was (`Long`).**

- **Why 18:** each number of 18 digits fits an `i64`, and so does the sum of two. With 19 digits, only some would fit.
- **One value has one form.** `Short` is used whenever the digits fit, also for what comes out of a calculation with long numbers. The last digit after the point is not 0, and 0 has no places, as before. So `==` and the keys of a `Map` compare the fields, and need no code that knows of two forms.
- **A calculation first tries it with short numbers.** If a number in between has no room, both are made long, and the code from before does it. There is no third way, and no operation has a limit that it did not have.
- **The long form keeps its code,** which moved to `std/core/decimal/long`.

`to_f64` divides the digits by a power of ten if both are exact as an `f64`: at most 2^53, and at most 10^18. A division of two exact numbers gives the nearest `f64`, which is what reading the text gives. All others are read from their text, as before.

## What we looked at
- **128 bits,** for 38 digits. The language has no such number, and a page would calculate with `BigInt` of two words.
- **The digits and the places in one word,** with 58 bits for the digits. It would save the object only when small values need none, and 17 digits instead of 18 make a border that nobody expects. It can still be done then, because nothing outside of the module knows the fields.
- **Always the same number of places,** such as four. It is not exact.

## How we know that it is the same
- 180,000 pairs of numbers by chance, against `decimal` of Python in native programs, and 20,000 of them in Node: sums, differences, products, quotients, rounded numbers, texts, the order, whole numbers, and the nearest `f64`. Most have 15 to 22 digits, many of them only 0, 5, and 9, or are next to 10^18, 2^63, 2^53, and the root of 2^63. No difference.
- The same pairs once with short numbers and once moved by 10^45, so that everything is long: the same values, the same texts, and the same keys.
- `tests/suites/decimal` has 3,500 more cases at the border, and `TYP_54_exact_numbers_of_both_lengths.ast` compares the two forms.

## What it gives
ns for each, the least of several runs on a busy machine. Go is `shopspring/decimal`, because its library has no such type.

| | Before | Now | Go |
|---|---|---|---|
| `+` | 463 | 45 | 88 to 142 |
| `*` | 207 | 44 | 62 to 95 |
| compare | 184 | 11 | 8 to 11 |
| `round(places: 1)` | 350 | 56 | 111 to 203 |
| `divide` | 566 | 102 | 462 to 517 |
| `parse` | 719 | 209 | 72 to 147 |
| as text | 438 | 311 | 136 to 232 |
| `Decimal.new` | 93 | 36 | 2 |

`Decimal.new` stays above our bar of 5 times Go: it makes one object, and Go none. In a page, `+` went from 3,860 to 510 ns, and the comparison from 2,210 to 90.
