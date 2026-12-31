# 0121 — An Array Knows Where Its Elements Are

**Date:** 2026-12-31

**Status:** decided. It is about the native target. Later steps are added here when they are built.

## Context
Two ordinary ways to write a program take a time that grows with the square of the data. In the first one, an array in a record is taken out of a map that still has it, something is pushed, and the record is put back. In the second one, a reader goes on with `rest.skip(1)`. Each step copies all elements, because an array and its elements are one object, so two arrays cannot have elements in common. With 100,000 elements, a step takes 147 µs and 13 µs.

Values never change, so arrays could always share elements. For that, an array has to say where its elements are.

## Choice
**The object of an array has the address of its first element**, in the word after its length. For now, the elements are always right behind that word. Everything that reads or writes an element goes through the address: compiled code, the runtime library (`objects::element`, `objects::set_element`, `arrays::words`), and the scripts of the debugger.

- **The address does not change while a function has the array.** So compiled code marks the read of it as one that may be done once, before a loop.
- **The object of a loop over a `Map` has such an address as well**, because compiled code reads its entries as it reads elements.

## What we looked at
- **An array of two words**, one of them with the start and the length. Loops are as fast, but a value of an unknown type is one word today, so an array in an `Option`, a map, or another array would need an object of its own. Of 665 records in the library, the packages, and the examples, 66 % would have at most four words, and not 72 %.
- **A question at each read** whether the array has its elements itself. Loops took up to twice as long.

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

The time of a short loop depends more on where its code lies than on any of this. So `fannkuch` and `matrices` were measured with their code moved by 0 to 28 bytes. In the middle of these, `fannkuch` takes 2.1 % longer than before, of which the address is 0.7 %. `matrices` takes as long as before (from 1.9 % less to 0.3 % more in three runs), but only with both changes: with the address alone, up to 5 % more.
