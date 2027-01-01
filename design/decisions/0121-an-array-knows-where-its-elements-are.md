# 0121 — An Array Knows Where Its Elements Are

**Date:** 2026-12-31

**Status:** decided. It is about the native target. Later steps are added here when they are built.

## Context
Two ordinary ways to write a program take a time that grows with the square of the data. In the first one, an array in a record is taken out of a map that still has it, something is pushed, and the record is put back. In the second one, a reader goes on with `rest.skip(1)`. Each step copies all elements, because an array and its elements are one object, so two arrays cannot have elements in common. With 100,000 elements, a step takes 147 µs and 13 µs.

Values never change, so arrays could always share elements. For that, an array has to say where its elements are.

## Choice
**The object of an array has the address of its first element**, in the word after its length. For now, the elements are always right behind that word. Everything that reads or writes an element goes through the address: compiled code, the runtime library (`objects::element` and `arrays::words` to read, `Own` to write), and the scripts of the debugger.

- **The address does not change while a function has the array, except when a part that only its caller has becomes shorter in place** (`less_of`). Compiled code reads the address again after a call that can change an array; it marks the read as one that may be done once only for static arrays.
- **The object of a loop over a `Map` has such an address as well**, because compiled code reads its entries as it reads elements.

## What we looked at
- **An array of two words**, one of them with the start and the length. Loops are as fast, but a value of an unknown type is one word today, so an array in an `Option`, a map, or another array would need an object of its own. Of 665 records in the library, the packages, and the examples, 66 % would have at most four words, and not 72 %.
- **A question at each read** whether the array has its elements itself. Loops took up to twice as long.

## Who may write into an array
A place that writes into an array which somebody else has is the worst mistake that this language can have: nothing crashes, only values are wrong. When arrays share elements, more places could make it.

**One function answers whether an array may change, and nothing can write without its answer.** `Own::of(array)` gives an `Own` if the caller has the only reference. Everything that writes into an array is a function of `Own`, and the only other way to get one is to make a new array. So the compiler of Rust finds a place that forgot to ask. This holds for the functions for arrays, for taking an array out of its place in another one, for the arrays in the nodes of a `SortedMap`, and for arrays that become a secret.

This costs nothing. Pushing a number and writing one now have a short way of their own, without what only objects need, and take 17 to 23 % fewer instructions than before. `fannkuch` takes 12 % less time.

What changes the result of `slice` makes its own copy (`arrays::copy`), because `slice` can share elements: sorting, and cutting a node of a `SortedMap` in two.

**A test looks at what everybody else sees.** It goes through all functions of the runtime library that need nothing but texts, arrays, maps, and numbers, and calls each three times: somebody else has the first argument, nobody has, or somebody has all that is inside of it, down to the arrays in the nodes of a map. All of it is written down before the call and after it. Before, the test compared only the counts. Five faults that were put in on purpose, one in each place that decides, are found by it.

**Random programs try to tell the difference** (`--kind places`). Several go on from one old array that lives on, and from parts of arrays and parts of those, also in maps and records, and every variable is printed. Old arrays have room behind them, because only there can a wrong `push` go unnoticed. A runtime library with exactly that mistake makes 27 of 40 programs differ from JavaScript.

## Whoever pushes to an array that others have takes the free places behind it
An array that grows gets free room. If others have it too, a push does not have to copy: the next place is free, and nobody else looks there, because each array has its own length.

- **A part** is an array without elements of its own: an object of 40 bytes with a length, an address, and a reference to the **whole**, the array that has the elements. A part of a part refers to the whole as well, so there are no chains. Compiled code reads a part as it reads any array.
- **The first one gets the place.** The whole counts how many places were taken, in a word behind its last place, so an array that never grew does not pay for it. Only an array that ends where these places end can take the next ones, and everybody else copies. If tasks share the whole, one atomic comparison decides.
- **The whole also counts its parts**, in the same word. When the last one is gone, what was put behind the elements of the whole goes too, and the places are free again.
- **A copy that a push has to make gets free room**, half of its length. So the first push to a shared array copies, and those after it do not.
- **An array may change if the caller has the only reference to it and to its whole.** This is still one function, `Own::of`. Its first half, `Own::at_once`, finds the usual case with two comparisons.

**What can be closed is never shared.** A file is closed when nobody has it any more. Behind an array it would stay open for as long as any part is there. So the compiler says for each type of elements whether something in it is closed that way: what the runtime library holds, which a module of the library calls `Held` or writes as a record without fields, a function, because it can have captured such a thing, and a type with one of these in it. This is a second bit beside "is an object" in the word about types, so the same code can have 32 type parameters and not 64. The compiler reports code with more; before, nothing counted them in a plain function, and a program with 65 read the bits of other types. In five of the examples, 0 to 7 % of the pushes in the program have it. With `ASTERION_CHECK_OBJECTS=2`, a program stops if the compiler was wrong about it.

The declarations alone do not say what the runtime library holds, because modules of the library write a `Held` themselves, for tests and handlers. So the name is in the table of what the compiler knows of the library. That nobody forgets one is checked: `asterion-abi` lists everything that the runtime library makes as an object of its own, each with its types in the library. One function makes these objects, and only from this list, and a test asks the compiler about each type in it.

A secret, whose memory is overwritten at the end, shares nothing either. Every array that gets elements of it is a secret too, such as a slice of a key: before, nobody overwrote those.

**What it brings.** A program that takes an array out of a map, pushes to it, and puts it back, once for each element:

| Elements | Bytes made before | Now | A step before | Now |
|---|---|---|---|---|
| 1,000 | 4.1 MB | 0.1 MB | 143 ns | 124 ns |
| 10,000 | 401 MB | 1.1 MB | 872 ns | 126 ns |
| 100,000 | 40,008 MB | 11 MB | 271,679 ns | 274 ns |

The times are the least of many runs on a busy machine. The difference at 1,000 is no larger than what they scatter.

A program that keeps each of the 3,000 versions of an array that grows needs 2.2 MB of memory and not 41 MB.

**What it costs.** Something that was pushed can live longer than before: until the last part of the same whole is gone, and not only until its own array is. There are never more of these than there was free room. Without the count of parts, it would have been until the whole is gone: a program that pushed a large text to each of 100 old arrays, and threw the results away, kept 10 MB of them. The free room of copies is 2.1 % more bytes in `matrices`, 0.7 % in `json_read`, and 0.2 % in `registry`.

`array_push` and `array_write`, whose arrays nobody else has, take 16 and 4 % fewer instructions for each round than before this change, because everything rare is in functions of its own. `sort_numbers` takes 4 % more. `fannkuch` takes between 2.3 % less time and 0.7 % more in three runs, and `matrices` about 2 % less. `json_read` and `registry` have 0.1 and 1.5 % more instructions.

**What the compiler says.** The warning about changes that copy (`[EXP-07]`) is no longer given for `push` and `concat` in a native program, because each step only adds the new elements. If something in the elements can be closed, each step does copy, and the warning says which type that is. In seven programs that lost the warning, a round makes 16 to 215 bytes, however long the array is. For a page, everything is as before.

**How it is tested.** Several tasks push to one array at the same time, and exactly one gets the place; or they push and let go again and again. Both run under Miri too, with many orders of the threads. The test of all functions of the runtime library calls each of them also with parts, whose whole somebody has or nobody. Of the random programs, 23 of 60 differ from JavaScript if a place is given out twice.

## A slice is a part
`skip`, `take`, `slice`, and what is made of them give a part of the array instead of a copy.

- **Only if the part is at least a quarter of the room of the whole**, else it is a copy. So a part never keeps more than four times its own size alive. There is no exception for small arrays: a thousand parts of 8 bytes that each keep 4 KiB would be 4 MB.
- **A part that nobody else has moves on itself.** `rest = rest.skip(1)` changes where it begins and makes nothing. When the rest gets below a quarter, it is copied once, and goes on in that copy. So a reader copies a third of the elements in all.
- **An array that never grew has no word that counts its parts**, and needs none, as nobody can take places behind it.
- **The last part can go while another task makes a new one.** Then the elements behind the whole are let go of first, and the places become free after that. Until then, nobody gets one of them.
- **Elements that can be closed, and secrets, are copied**, as with `push`.

What is left: `all.skip(i)` for each `i`, with all results kept, still copies those below a quarter, a sixteenth of what it was.

| Program | Without parts | With them |
|---|---|---|
| A loop with `rest = rest.skip(1)`, 10,000 elements | 400 MB made | 0.1 MB |
| The same with 100,000 | 40,004 MB, 1.44 s | 1.1 MB, under 0.01 s |
| `all.skip(i)` for each of 10,000 `i`, all kept | 400 MB made | 25.5 MB |
| The larger of the largest in two halves, and so on, 100,000 | 20.6 MB made | 11.2 MB |

What lives longer: the elements before and behind a part stay as long as it does, so what they hold is freed later than before. That is why elements that can be closed are copied.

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
