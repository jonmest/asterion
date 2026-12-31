# 0121 — An Array Knows Where Its Elements Are

**Date:** 2026-12-31

**Status:** decided. It is about the native target. Later steps are added here when they are built.

## Context
Two ordinary ways to write a program take a time that grows with the square of the data. In the first one, an array in a record is taken out of a map that still has it, something is pushed, and the record is put back. In the second one, a reader goes on with `rest.skip(1)`. Each step copies all elements, because an array and its elements are one object, so two arrays cannot have elements in common. With 100,000 elements, a step takes 147 µs and 13 µs.

Values never change, so arrays could always share elements. For that, an array has to say where its elements are.

## Choice
**The object of an array has the address of its first element**, in the word after its length. For now, the elements are always right behind that word. Everything that reads or writes an element goes through the address: compiled code, the runtime library (`objects::element` and `arrays::words` to read, `Own` to write), and the scripts of the debugger.

- **The address does not change while a function has the array.** So compiled code marks the read of it as one that may be done once, before a loop.
- **The object of a loop over a `Map` has such an address as well**, because compiled code reads its entries as it reads elements.

## What we looked at
- **An array of two words**, one of them with the start and the length. Loops are as fast, but a value of an unknown type is one word today, so an array in an `Option`, a map, or another array would need an object of its own. Of 665 records in the library, the packages, and the examples, 66 % would have at most four words, and not 72 %.
- **A question at each read** whether the array has its elements itself. Loops took up to twice as long.

## Who may write into an array
A place that writes into an array which somebody else has is the worst mistake that this language can have: nothing crashes, only values are wrong. When arrays share elements, more places could make it.

**One function answers whether an array may change, and nothing can write without its answer.** `Own::of(array)` gives an `Own` if the caller has the only reference. Everything that writes into an array is a function of `Own`, and the only other way to get one is to make a new array. So the compiler of Rust finds a place that forgot to ask. This holds for the functions for arrays, for taking an array out of its place in another one, for the arrays in the nodes of a `SortedMap`, and for arrays that become a secret.

This costs nothing. Pushing a number and writing one now have a short way of their own, without what only objects need, and take 17 to 23 % fewer instructions than before. `fannkuch` takes 12 % less time.

What changes the result of `slice` makes its own copy (`arrays::copy`), so that `slice` can share elements later: sorting, and cutting a node of a `SortedMap` in two.

**A test looks at what everybody else sees.** It goes through all functions of the runtime library that need nothing but texts, arrays, maps, and numbers, and calls each three times: somebody else has the first argument, nobody has, or somebody has all that is inside of it, down to the arrays in the nodes of a map. All of it is written down before the call and after it. Before, the test compared only the counts. Five faults that were put in on purpose, one in each place that decides, are found by it.

**Random programs try to tell the difference** (`--kind places`). Several go on from one old array that lives on, and from parts of arrays and parts of those, also in maps and records, and every variable is printed. Old arrays have room behind them, because only there can a wrong `push` go unnoticed. A runtime library with exactly that mistake makes 27 of 40 programs differ from JavaScript.

## The way out of a loop comes first
The address is read once before a loop only if Cranelift takes it out of the loop. It never did, for nothing at all: it visits the second block of a branch before the first one, and once it was outside of a loop, it takes nothing out of that loop any more. Our loops ask whether to go on, so the way out was the second block. Now they ask whether to end. This is a change of its own and does not depend on arrays.

## What it costs
Each array takes 8 bytes more. That is 1.7 % of the bytes that a program makes which reads JSON, and 1.3 % in one with many small records and arrays; the most memory that they use at once is the same.

Instructions, compared with before, in 15 programs of `benchmarks/`:

| | Fewest | Most |
|---|---|---|
| The address | 0.91 (`array_write`) | 1.05 (`matrices`) |
| And the way out first | 0.90 (`array_write`) | 1.02 (`matrices`) |

The way out first alone saves up to 3 % in eleven of them, and costs up to 1.3 % in four. What it costs is this: something that was calculated in each round is calculated once, and then has to stay somewhere. If the loop has calls, it goes to the stack and back. In `spectral`, one function saves 13 values and not 3.

The time of a short loop depends more on where its code lies than on any of this. So `fannkuch` and `matrices` were measured with their code moved by 0 to 28 bytes. In the middle of these, `fannkuch` takes 2.1 % longer than before, of which the address is 0.7 %. At the position that its code happens to have, it takes 7 % longer. `matrices` takes as long as before (from 1.9 % less to 0.3 % more in three runs), but only with both changes: with the address alone, up to 5 % more.
