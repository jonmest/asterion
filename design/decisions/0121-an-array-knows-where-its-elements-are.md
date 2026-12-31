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

## What it costs
Each array takes 8 bytes more. A read takes one more instruction if it is not in a loop, and mostly none in one.
