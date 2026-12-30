# 0103 — Many Cases in One Test

**Date:** 2026-12-30

**Status:** Decided. It is in `[MOD-43]`, `[MOD-25]`, `[MOD-44]`, `[MOD-30]`, and `[MOD-22]`. It takes the place of `forall`.

## Context
`std/testing` had `forall(fn(items: Array[i32]) { .. })`: values by chance, made from the type of a parameter. Four things were missing or wrong:

- **All combinations of a few values** were loops inside of each other, and a failure did not say for which values.
- **A test could not say how its values are made.** Whoever wanted a number from 1 to 5 took a `u8` and wrote `1 + number % 5`, and a type needed an `Arbitrary` for a single test.
- **Two limits were hidden.** An input with more than 2000 choices was given up without a word, and so was the search for a simpler one after 5000 tries. A property that returned early for most inputs passed as if it had looked at all of them.
- **The compiler knew `forall` by its name**, to refuse it outside of tests. No package could write a function like it.

## Choice
**Two functions run a block, and the block chooses its values.**

```ml
every_case {
  let role = one_of([Owner, Editor, Guest])
  let is_retired: Bool = any()
  assert(may_write(role, is_retired) == (role != Guest && !is_retired))
}
```

`random_cases(1000) { .. }` has the same block. A choice stands where its value gets a name, so the values have names in the code, a later one can depend on an earlier one, and a helper is an ordinary function with `does Choices`. Both functions are nothing but a handler of this effect.

- **`any()`** is the name for a value of a type with `Arbitrary`. `let events: Array[Event] = any()` says what is meant: this holds for any events. We looked at `arbitrary()`, which is a word that few people know, `made()`, which does not say by whom, and `some()`, which looks like `Some`.
- **`one_of` takes a range as well as an array.** So there is no function of its own for numbers. A trait, `Choosable`, says what it can take, and `Range` got `get(position)`, as arrays have it: a range from 0 to a million makes no array.
- **`array_of(lengths) { .. }`** is there although a loop could do the same. With it, a failure shows one array and not each element, and a failing array gets shorter by its elements.
- **The number of `random_cases` is always written.** A default would be one more thing that a reader has to look up.
- **`most:`, `most_tries:`, and `most_choices:`** are parameters with a default value. When one of them decides something, the message says so. The first two were needed as limits. The third one is only for a value without an end: a case with too many choices is a failure now and no longer left out, so nothing is given up in silence.
- **`assume(condition)`** says that a case does not count. `return` still ends a block, and then the case counts, as everywhere.

**Ten times.** `random_cases` tries others for the cases that do not count, at most ten times as many as it was asked for. That is what QuickCheck does. If it cannot get as many as it was asked for, or if less than a tenth of `every_case` counted, a line below the result says how many. It is no failure: a rare condition can be what the test is about, and `assume` is there to be read.

**`only: [1, 2]` runs one case again**, and the message has the whole call to paste. Such a test never passes. Otherwise it would stay in the code, and all other cases would be left out without a word. We looked at a flag of `asterion test`: it would need the name of the test, the function in it, and the numbers, for something that is needed for a few minutes.

**What a failure shows is found out only then.** `one_of` and `any` hand over a function that writes the text. A thousand cases with large values write none.

## Only tests can do this: the effect `Test`
A program must not catch a panic. The compiler had a list of five functions that only tests can call: `assert_panics`, `forall`, `random.seeded`, and `in_test` for Postgres and for Redis. A package that wrapped one of them could not be compiled at all.

`Test` is an effect without operations, as `IO` is. A `test` has it, `main` cannot have it, and nothing can handle it. So the rule that every function names its effects does all of the work, and the list is gone:

- A function for tests says so in its type, also in a package: `fn cases_of(..) -> Unit does Test`. Before, only the place of a file said it.
- A helper in a test file that calls `assert_panics` has to write `does Test` now. In this whole repository, five functions had to.
- What the library uses for `every_case` is public: `panic_of`, `testing.seed`, `testing.note`, and `testing.remark`, and the operations of `Choices`. A test in `tests/conformance/modules/` writes a function of this kind with them.

We looked at a word before `fn`, such as `test fn`. It would be a second way to say what a function needs, with rules of its own for closures and for functions that are passed on.

## How simple cases are found
`random_cases` keeps the numbers behind the choices, and tries fewer and smaller ones. This was so before, and it has no other way to make a value small that a helper made. Three things are new:

- Arrays become shorter and all choices of a part become 0 first, before single ones are tried. A case with thousands of choices counts as several tries. Without both, a failing array of ten thousand numbers took longer than a test may.
- `Choices.begin` and `Choices.made` stand around each value. So a failure shows an array and not the choices inside of it, and an element can be taken out of an array together with one from its length.
- A choice between few things takes the first one more and more often the further a case goes, or types that contain themselves would not end. It counts from the start of each element of an `array_of` now. Before, all colors after the thousandth choice were red.

## What is given up
- A block can fail in up to four ways with `?`, as that of `async.retry`. A test can fail in any number of ways.
- `one_of` asks for `Debug`, because its values are shown.
- `any()` in `every_case` for a type without a small number of values fails: there are too many cases. `array_of(0..=2) { any() }` is the way to write it.
- A value whose parts have to fit together, such as two numbers with a fixed sum, is not always made as simple as it could be.

## Other languages
| Library | Form | What we took or left |
|---|---|---|
| QuickCheck, ScalaCheck | A function with parameters, and `Gen` for how they are made | The tenfold for cases that do not count. A `Gen` is a second language for values; an effect needs none |
| Hypothesis | `@given`, `data.draw(..)`, `assume` | The numbers behind the choices, `draw` in the middle of a test, and `assume` |
| proptest | Strategies, and a file with failures that is written by itself | Nothing. A file that nobody asked for is one more thing to look after |
| pytest `parametrize`, JUnit | Lists of values above the test, and one result for each | All combinations. One result for all, because a hundred lines that say `ok` hide the one that matters |

## Reconsider if
- Tests often need more than four kinds of failures in a block.
- People leave `assume` in tests where hardly anything counts, and the line below the result does not help.
