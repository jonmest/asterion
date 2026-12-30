# 0106 — A Check That Does Not Help Does Not Count

**Date:** 2026-12-30

**Status:** Decided. The owner decided that only a comparison counts that excludes the 0, and wants a clear boundary and not half a way. Where the boundary is, is decided here. Rule: `[TYP-65]`.

## Context
The compiler warns when a value from outside can cause a panic. Any comparison of the value turned that off:

```ml
if libraries == 1 { return print_line("one library") }
print_line("${1000 / libraries}")
```

There was no warning, and the program ended with a panic when somebody wrote `0`. That is worse than no warning at all: a reader who has seen the warning elsewhere believes that this place is fine. A comparison in one branch also counted in the other one, and `items.is_empty()` counted for everything in `items`.

## Choice
**The compiler works out which numbers a value can be,** and not whether something was compared. It begins with those of the type. Each comparison leaves some out on its way through the code, and where two ways meet, a number is possible if it is on one of them. What is calculated moves the numbers with it. Then a divisor is wrong if it can be 0, and that is one sentence that a person can remember. We looked at a list of forms that are fine, such as `!= 0` and `> 0`. It would need an entry for `count - 1` after `count > 1`, one for `max(1)`, and so on, and nobody would know what is on it.

**The boundary is what is written in the code.** A comparison with a number in the code is judged, with everything that belongs to it: `&&`, `||`, `!`, variables, patterns, and functions of the program that give the answer or fail. A comparison with anything else counts as a check, because nobody can say what it means: `count < limit` can be right when `limit` is never less than 1. We would rather miss a mistake there than warn about right code, because people stop reading a warning that is often wrong.

**A position needs an upper limit.** With a length it is clear, and any length counts: two arrays that belong together are common, and the compiler cannot know which these are. `<=` with a length does not count, which is the most common mistake of this kind. A number in the code counts if the length is not known, as in `digits[position]` after `position < 16`. If the elements are written in the code, the compiler compares the two numbers.

**The same for what is as easy to say:** the number of bits of a shift, conversions such as `to_u8`, and the count of `repeat`, which has to be limited somehow. `slice` and `insert` allow the length itself.

**Two kinds are left as they were, and the rule says so.** For a text that may not be empty and for `low` and `high` of `clamp`, any comparison counts. The first is nearly always checked with `is_empty()`, and the second would need what is known about two numbers together. No program that we have shows a wrong check there.

**A closure knows what is known where it is made,** and what is compared after it in the function counts as well, because it can run there. In a program whose `main` begins with `with`, all of the rest is such a closure, and is judged as if it stood in the function.

**A variable that a loop changes is not followed after the loop.** The compiler looks at the first round, in which everything that it says is true, and not at what a later one can make of it.

**A length is at most 2^31 - 1.** An array that is longer hardly fits into the memory. Otherwise `items.len().to_i32()` would be a warning in many programs, and never a mistake.

## What we did not choose
- **An error in place of the warning.** The program is valid, and the compiler does not see everything.
- **Types for numbers that are not 0.** `NonZero` would make it certain, and every calculation with such a number would need a conversion. `try_div` says the same where it matters.
- **A solver for formulas,** as in Dafny or Liquid Haskell. It would judge `count < limit` as well. But whoever reads the message has to understand why, and a small change of the code can make it give up.
- **Going through the rounds of a loop until nothing changes.** The ranges would grow to all numbers in nearly every loop, and then the compiler would warn about right code or say nothing.

## What it found
In the examples, the packages, and the tests of the suites there is no new warning, and none that is gone. No place in them has such a check. The standard library was a harder trial: for once, its functions were followed as if everything that they get came from outside. That gave 18 places with a check that did not count. In 11 of them the code was right, and the rule was changed: after `at + 2 <= bytes.len()`, the parts of the sum are limited as well, and `letters[byte / 4]` is a table for its index. Of the 7 that are left, 3 would be right about a value from outside, such as `" ".repeat(indent)`, and 4 are about positions that the library keeps itself.

## Costs
About 2,600 lines more in the compiler, half of them for the ways through the code and half for the numbers. `asterion check` takes as long as before.

It also found that functions that each call the next one twice took twice as long for each more of them, before this change as well. A way that is known already is not counted again now.
