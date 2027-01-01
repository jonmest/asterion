# 0124 — Loops That Hand On an Array

**Date:** 2026-12-31

**Status:** decided. It is only about the native target.

## Context
`numbers.map(f).filter(g).sum()` over a million `i64` takes about 30 times as long as one loop by hand. Each step makes a whole array that is read once.

What an element of `numbers.map(fn(n) n * 3)` costs, on a busy machine:

| Elements | in the program | in the system |
|---|---|---|
| 1,000 | 13.8 ns | 0 |
| 30,000 | 12.6 ns | 0 |
| 300,000 | 12.2 ns | 4.5 ns |
| 1,000,000 | 15.0 ns | 5.6 ns |

- **The call that adds an element** is the largest part, at every size: about 88 of 97 instructions. It will be written into compiled code when arrays have packed elements (decision 0121).
- **Fresh pages** come second. An array of a million elements needs 8 bytes for each, and the system handed out 12.4: the smaller blocks while the array grows are the rest.
- The counts of the elements cost nothing here, because these are numbers.

## Loops become one
**The rule, without names.** An array begins empty, one loop only adds to it, and after that one loop only reads it, from its first element to its last. Then the code of the second loop goes to where the first one adds, and the array goes away. It is a pass of the simplifier of MIR (`loops/join/` of `asterion-mir-simplify`), so `map`, `filter`, `zip`, `sum`, and a loop that a person writes are the same to it. JavaScript and a program for a debugger do not go through it.

- **A function with a loop comes to its call for this**, although decision 0109 keeps such functions out: `sum` goes through an array, `zip` fills one, and a closure can have a loop of its own. It comes only if its loop becomes one with another, or the array goes away then.
- **An array of numbers of which only the length is read** becomes a number that counts, as in `items.filter(f).len()`.

**What a program does stays the same.** Before, all of the first loop ran, and then all of the second. Now they take turns. So only loops are joined that nobody can watch: they calculate, read values, and change variables that the other one does not touch. A loop that calls something unknown, performs an operation, or reads what the other one changes stays as it is.

**Panics stay exact.** `n * 2` can panic, so in nearly every chain two loops can. Joined, another panic could come first. So a joined loop never says that it panics. It jumps out, the variables get their old values back, and the loops run again from the start as they were. They panic with the right message, at the right place, and with the right calls. This works because values never change and nothing else happened. The price is a second copy of the loops, which runs only before a panic.

**An array can stay.** If code after the reading loop still needs the array, the array is still filled. The reading loop runs beside the filling loop, and a loop that can leave early does not run beside it. The statements that make a copy or a length of the array, which the loop no longer needs, run after the joined loop when later code uses them.

**An empty array is empty also as part of the program.** A literal `[]` with one-word elements is a static array. The rules for loops and arrays read that as an array that begins empty, as one that is made in the function.

**An early end stays exact.** If `find` has its element, the step before it could still panic for a later one. So the rest of the first loop runs before the second one leaves, but without the array.

**An array that would be too large stays a panic** (`[TYP-60]`), also if it is not made any more. An array that comes from another array fits. For a range, one question before the loop is enough, and what remains counts its elements.

**What is let go of.** Loops that are joined have no effects, so a file or a connection that an array had last is closed after both loops in place of between them, and nothing happens in between that could show it. An array of objects never becomes a number, because then they would go before the loop ends.

### What we looked at
- **A sentence in the specification** that leaves open which of two panics is reported. The pass would be smaller. But the same program would then say different things on its two targets, and in a debugger.
- **To join loops with effects**, if only one of the two has them. Nothing could be run again then, and who has a file last could close it at another time. What such a loop does takes much longer than the array.
- **The text of a panic of the joined loop**, with a note of where the other one was. It would have to be right for each step, and the loops as they were are right already.

### What it does not do
- A chain in a function with `defer`, in a program that answers requests. The way out of each panic runs the deferred code there, and the pass does not look behind it.
- Loops over a map, a set, or a type of the program as the second loop. They can be the first one.
- `flat_map` whose closure writes an array out, as in `fn(n) [n, n + 1]`: this small array stays.

### What an element costs
Instructions for each of 300 `i64`, and how many objects a chain makes, before and after both parts of this record:

| | before | after |
|---|---|---|
| `map`, `filter`, `fold` | 176, 17 objects | 22, none |
| `zip`, `map`, `sum` | 535, 318 | 27, none |
| `enumerate`, `filter`, `map`, `sum` | 554, 325 | 14, none |
| `map`, `max` | 371, 309 | 21, none |
| `map`, `find` | 115, 9 | 16, none |
| `filter`, `len` | 54, 7 | 19, none |
| `map`, `filter`, `sum` over a range | 165, 16 | 29, none |

The loop by hand for the first one takes 22 instructions as well.

### What a loop by hand still loses against Go
Go needs 0.7 ns for an element of `map(n * 3)`, `filter(n % 2 == 0)`, `sum()` over a million numbers. We wrote our loop in assembly as the compiler makes it, and changed one thing after the other. The machine was busy, so only the differences count:

| The loop, each with one more change | every second number is even | even by chance |
|---|---|---|
| as it is | 2.2 ns | 6.4 ns |
| the jump looks at the overflow flag itself, and not at a copy of it | 1.6 | 5.3 |
| `% 2 == 0` looks at one bit | 1.8 | 5.0 |
| the test stands at the end of the loop, and the position is not masked | 1.5 | 4.7 |
| it chooses between the number and zero, in place of a jump over the addition | 1.2 | 1.2 |
| no question whether a result fits (with the jump again) | 0.9 | 3.6 |

- **The choice is worth the most**, because a processor cannot guess a jump that depends on chance. It needs a pass that turns a short branch into a choice, and only where the calculation inside cannot panic for a value that is not chosen. It is not part of this record.
- **The jump on the flag** is a matter of Cranelift, which copies the flag first. It needs a change there.
- **The question whether a result fits** is what the language promises (`[TYP-43]`). It costs about 0.3 ns here, and stays.

### How we know that it is right
- `Unfit::Stops` in MIR marks a calculation that says nothing if its result does not fit. The check of MIR refuses a program in which nobody asks after one.
- Tests run programs in three ways: joined, as for a debugger, where nothing is joined, and in JavaScript. All write the same, and the first two list the same calls.
- Random programs of a kind of their own (`--kind chains`) do the same. More than half of them end in a panic.

## An array gets its room before the loop
If a loop adds one element in each round, and it is known before the loop how many rounds it has, the array gets its room at once (`room.rs` of `asterion-mir-simplify`). It is a rule about loops, and knows no function of the library. `map`, `to_array`, and `Array.repeat` fit it, over an array and over every range, and so does a loop that a person writes with `push`. `zip` and `enumerate` went through a range of positions with a closure. They are plain loops now, which also saves the range.

It does not fit `filter`, whose length nobody knows, and not yet maps and sets.

A loop can end early, so an array gets room for at most 16 million elements in advance (128 MiB, which take no memory before somebody writes there). A larger one grows as before.

| `numbers.map(fn(n) n * 3)` | before | after |
|---|---|---|
| Bytes from the system for each element, 300,000 | 8.4 | 0.4 |
| Bytes from the system for each element, 1,000,000 | 12.4 | 8.0 |
| Most memory of the program, 1,000,000 | 23.7 MB | 21.2 MB |
