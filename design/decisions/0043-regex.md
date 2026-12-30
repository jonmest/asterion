# 0043 — Regular Expressions on `regex`

**Date:** 2026-12-22

## Context
Programs split and rewrite text, and the standard library had no regular expressions. A pattern written by a person, or made from a value, should be checked, should find the parts of text that it names, and should never take more than linear time.

## Choice
- **`std/regex`** (`[PRG-51]`) on the crate `regex` `=1.13.2` (MIT OR Apache-2.0), without its default features but with `std`, `unicode`, and the parts that make it fast (see below). The crate's finite automata give linear time for every pattern.
- **A tagged template `regex"..."`** makes a pattern. When its text has no values, the compiler checks it with `regex-syntax`, which is already in the compiler's dependency tree, and reports a mistake at the pattern. A backslash in it needs no second one (`[EXP-29]`). Other patterns are checked when they are made.
- **Four functions of the runtime library** do all of the matching: check a pattern, find the matches, find the groups of the first match, and give the group names. `std/regex` makes the matches, replacements, and splits from their character offsets with the text functions of `std/string`. The crate is only called from `asterion-runtime-values`.
- **The start program with TLS has regular expressions**, through the feature `regex` of the runtime library, which is on unless the features are chosen. A program that uses them needs at least that start program; `asterion-start-plain` does not have the crate, and no fourth start program is needed. The table of runtime functions has stubs without the feature, so the image of every program fits every start program.
- **On JavaScript only patterns whose parts mean the same there work**: one between `^` and `$` with characters, simple classes, `.`, groups, and one of `*`, `+`, and `?` at most, without escapes, `|`, or `{}`. It is matched with JavaScript's own engine on that small part, where it takes linear time. Another pattern says when it is made that only the native target has it.

## Costs
- The runtime library has 4 more packages: `regex`, `regex-automata`, `regex-syntax`, and `aho-corasick`. The compiler had `regex-syntax` already.
- `asterion-start-plain` is 2,147,824 bytes without the crate (its four functions are stubs). `asterion-start` with the crate is 5,138,128 bytes, 876,544 more than the same start program without the feature (`4,261,584` bytes). `asterion-start-postgres` is 5,937,040 bytes.

- **The fast parts were left out at first,** to keep programs small, and nobody had measured what that costs. On 2026-12-30, on a log of 40,000 lines, in Rust, with the best of five rounds:

  | Features | Address of a mail | Date with three groups | One word | Size of the program |
  |---|---|---|---|---|
  | `std`, `unicode` | 171.8 ms | 178.0 ms | 88.3 ms | 1,319,480 bytes |
  | and `perf-dfa`, `perf-inline`, `perf-cache` | 4.0 ms | 4.0 ms | 3.5 ms | 1,483,320 bytes |
  | and `perf-literal` | 4.4 ms | 2.5 ms | 0.1 ms | 1,806,936 bytes |
  | and `perf-onepass`, `perf-backtrack` | 4.4 ms | 2.5 ms | 0.1 ms | 1,851,992 bytes |

  We take all of them. The last row gained nothing on this log, but it finds the groups in a short text faster. There is no new package, and `asterion-start-plain` does not grow.

- **Each use of a pattern shares the compiled one.** At first each use got a clone, and a clone of a `Regex` has empty tables, which the match then fills anew. With the fast parts, these tables are larger, so short texts became slower. In a program with `std/text/regex`, for each line of 60 characters:

  | | `is_match`, a date | `find_all` with two groups |
  |---|---|---|
  | Without the fast parts, cloned | 2,190 ns | 7,771 ns |
  | With them, cloned | 11,490 ns | 6,303 ns |
  | With them, shared | 293 ns | 1,355 ns |

  Every pattern still takes linear time.

## What we did not choose
- **A pattern language of our own.** The crate is audited, fast, and its syntax is known. Writing another engine would be more code and more mistakes.
- **JavaScript's `RegExp` for every pattern.** Its matching can take exponential time on patterns with nested repetition, and its escapes, `.`, and character classes mean other things than in the crate. Only the part whose meaning is the same is there.
- **A compiled pattern as a value of the language.** A `Pattern` is text, so that it can be compared, printed, and used in every task. The runtime library keeps up to 256 patterns that the program uses in their compiled form, for all threads, because compiling one takes some hundred times as long as most matches. (Each thread kept 16 of its own first: a program with 17 compiled one for each match.)

## Reconsider if
- A program on a page needs patterns outside the small part above through other means than the native target.
- The size of `asterion-start` matters enough to put regular expressions in a fourth start program.
