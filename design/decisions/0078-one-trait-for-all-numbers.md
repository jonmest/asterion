# 0078 - One Trait for All Numbers

**Date:** 2026-12-23

## Context
Each of the nine types for whole numbers had its own module, 2,600 lines that differed in the name of the type, and `f32` and `f64` had two more. They had come apart: a mistake was repaired in one and not in the others. A function for any type of whole number could not write `n * 2`, only `N.one() + N.one()`. `items.len().to_i32()` did not exist, so about a hundred places wrote `.try_to_i32().unwrap_or(0)`, which turns a number that is too large into a 0 that nobody sees. `sum()` of an array gave an `Option`, and `fold` was three times slower than a loop.

## Choice
- **Three traits have the functions, and each type is one line.** `Numeric` has what all eleven types share: the ends, `modulo`, and the conversions. `Integer` and `Float` require it and add the rest. The two alone would have needed each conversion twice. The name is not `Number`, because `std/encoding` has a type that is called so.
- **Only the types of the language implement them.** That makes a number in generic code simple, see below, and the compiler can make each of them as fast as code for one type. A type of a program gets `sum` and the operators from `Zero`, `One`, `Add`, and the others.
- **`2` in generic code is `N.from_u64(2)`, and the compiler checks it.** Rust has nothing like it, and people write `N::from(2).unwrap()`. In Haskell each number is `fromInteger` and in Swift a type chooses its literal, and in both a number that does not fit is found when the program runs. Here every type is known, so a number that some type does not have is an error where it is written: 0 to 127 for whole numbers, because `i8` ends there, and nothing below 0, because `u8` has none. For `Float`, a whole number has to be exact in an `f32`, and `0.1` is the nearest number of each type.
- **`to_i32()` panics for a number that does not fit, as `a + b` does, and `try_to_i32()` gives an `Option`.** The message has the number: `300 does not fit u8`. It is one word shorter than the mistake that people made before.
- **A function that asks for more than its trait is written beside the trait,** and is called with a dot: `fn sum[I: Iter[Item = T], T: Zero](items: local I) -> T`. Rust has bounds for one function of a trait, `where Self::Item: Sum`. That is a second way to write a bound, and implementations would have to be checked without knowing whether the function exists for them. A function beside the trait is one that the language had. It also can have default values, which functions of a trait cannot, so `x.round()` and `x.round(places: 2)` are one function.
- **The sum of nothing is 0 and the product 1, as everywhere in mathematics,** and `min` and `max` of nothing are `None`, because there is no such number.
- **What a call knows is used in Core, for all functions.** A function with bounds for numbers, or one that goes through an `Iter`, is made once for each type, as functions of traits already were (0074). In a native program, a function that calls the function that it gets comes to the place of the call. Both work on every function that is short and does not call itself, and not on a list of names. JavaScript is left out of the second: V8 does the same, and pages would be larger.
- **`usize` has 53 bits in all functions for bits,** also where a machine would have 64, so the results are the same in a page.
- **A range asks only for `Step`,** which counts the values of a type, and not for `Integer`. So days can have ranges too, and a range never calculates with its own type, whose ends can be too far from each other for it: from -128 to 127 are 255.
- **A `Decimal` has seven digits in each part and not one.** Two parts multiplied fit a `usize`, and seven digits still are a piece of the text. The division is the one of Knuth. `round`, `to_fixed`, and `Zero` are called as those of `Float`.

## What we did not choose
- **A text for each base, `to_hex` and `parse_hex`.** `to_base(16)` and `parse_base(text, 16)` do it for 2 to 36.
- **Checked functions that are nothing else than another one:** `checked_neg(x)` is `0.try_sub(x)`. `try_rem`, `try_clamp`, and the shifts stayed, because warnings and the editor offer them in place of what can panic.
- **`checked_sum`.** Nothing used it, and a `fold` with `try_add` says the same.
- **A width, a sign, and separators in the text of a number.** No program here needs more than `pad_start`.
- **Taking closures apart in MIR,** where functions are put in place of calls already. A closure is an object there, and the code would have to be found again behind it. In Core it is still written at the call.

## Costs
- Messages name the trait: `Integer.parse can fail with NumberError`.
- The code of a function that gets a closure is there once for each call that knows it. Limits of 150 expressions for the function, 6 functions in each other, and 4,000 expressions for a body keep that small.
- A function that names an effect and also has a type parameter that stands for the same effect is still called: only the call keeps apart who catches a failure.

## Reconsider if
- Programs want their own types of numbers in generic code. Then the rule for numbers in the code needs a trait that a type chooses it with, as in Swift.
