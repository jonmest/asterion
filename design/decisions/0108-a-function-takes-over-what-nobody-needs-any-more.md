# 0108 — A Function Takes Over What Nobody Needs Any More

**Date:** 2026-12-30

**Status:** decided. It is how the native target follows `[ARC-14]` and `[EXP-07]`. It takes the place of the passes that decision 0022 describes for this target.

## Context
An array, a map, or a text changes in place if nobody else has it. In `bag = bag.added(item)`, nobody else needs the old `bag`, but the compiler copied all of its items in each round: a function only borrowed its parameters, so its caller always kept a reference. 100,000 rounds took 23 s, and 4 ms if the same code stood in the loop. People should not have to give up a function to be fast.

The counts came from six passes. The first one gave each value more references than it needed, and the others took some of them away again, each with rules of its own.

## Choice
**One pass goes through each function from its end to its start** (`asterion-mir-counts/src/counts.rs`). So it knows at each place which values are still needed. What needs a value last takes over its reference, and only who comes before that adds one.

- **Parameters.** A function takes over what it hands on or changes, and borrows what it only looks at. The pass finds this for all functions together, also through several of them. A call says which arguments it gives away, and the check of MIR (`[ARC-19]`) compares both sides.
- **Records that are built again.** `{ ..found, leaves: found.leaves + 1 }` takes `found` over as well, although it only reads from it. Otherwise the old record would keep the array that the new one has, and the next change of it would copy.
- **Changes in place.** The functions of the runtime library that change an array, a map, or a text take over their first argument. They look at the count: with one reference they change the object, with more they make a new one. There is no second set of functions that always copies.
- **Reading borrows.** A part of an object needs no count while the object is there. A cell, which other code can change, is the exception as soon as such code can run. The lowering marks cells (`Holds::Cell`), and no pass guesses them.
- **Nothing from a cell is lent to code that runs.** In `a = sorted(a, fn(n) { a = a.push(0); n })`, the closure gives `a` another array while `sorted` still reads the old one. At first, this pass asked only what is needed *after* a call, so `sorted` got the array without a reference, and read memory that was free. So what a call gets counts as needed while it runs. The value that was read from the cell itself gets the reference; its elements and fields are kept by it. The code that runs can be a closure, a clause, deferred code, or another task, and can have the cell in another local.
- **A function that is used as a value borrows all of its parameters**, because its callers do not know which one it is. Most of them are known after decision 0109, and then this rule is not needed.

## What we looked at
- **A second copy of each function that owns its arguments.** It helps function values too, but each function would be there twice.
- **Marks that people write**, as `move` in other languages. The compiler can find this itself, so nobody should have to learn it.

## How we know that it is right
The check of MIR (`[ARC-19]`) had the same gap as the pass, so it said nothing. It now has these rules, and a program that breaks one is not built:
- Code that runs gets nothing that is borrowed from a cell.
- After code ran, or a cell got a new value, nothing that was borrowed from *any* cell is used, because two locals can have the same one.
- A cell goes only to locals that are marked as cells, also through a closure, a call, or a copy.
- A local without counts that stands for an object, such as the handlers of a function, needs the object that it was read from, and goes into no other object.

Two more rules run only in debug builds of the compiler, which the tests and the random programs use:

- The value of a stop, which no count shows, is passed on exactly once on each way.
- A place from which an array was taken for a change has one again before other code runs or reads it.

They follow the shapes that the lowering and the simplifier make today. In 768 programs of the repository they found nothing, but random programs then showed four right shapes that they did not know, and refused 33 of 500. They know these now, but nobody proved that there are no others, and the check runs in every build of a program.

The rule about stops does not see:

- a stop that goes on in the place of another one, and forgets the value of that,
- a value of which only some of the ways that meet have one: the signal beside it says which, and the rule does not follow the signal,
- whether the value is really an object, if the class of the `handle` is that of a type parameter.

The last rule found a second fault of the simplifier (decision 0109). If a clause has a `handle` that goes on after `resume`, its fiber gets the handlers of the clause. When the clause came to its call, these handlers stayed in a local without counts, and the function let go of the clause that had them. Now the object itself stands there. Only the value of a stop is passed on without a count, and only two functions of the runtime library take one.

A test makes the pass leave out one reference after the other, and the check has to refuse the program each time. With the pass as it was at first, 47 of 761 programs of the repository break the first rule. Random programs of a kind of their own (`--kind shared`) change a variable while others read its value, and the native ones write over the memory that they free.

The passes and the check believe one table: what each function of the runtime library takes over, and whether code of the program can run meanwhile. So a test of the runtime library calls 72 of its functions that need only texts, arrays, maps, and cells, and compares the counts before and after with the table. All functions that take something over, change what they borrow, or lend something are among them. Each is called once with an argument that somebody else has as well, and once with one that nobody else has. Whether code of the program can run is not measured: the table says that it can, except for the few functions where somebody made sure that it cannot.

What the check does not see: whether a program calculates the right thing, whether a position that is checked again while a place is empty fits, whether really no program comes to the panic after the last arm of a `match`, whether an object that tasks share is marked as shared, objects that hold each other in a circle, and the machine code that is made from MIR. There, the random programs and the tests of both targets are what we have.

## What this changes for a program
- A value goes away right after its last use, and not at the end of its block. The memory is free earlier. A time that a program takes around a call can now include letting go of its arguments.
- A channel of a subscriber that nobody has any more stays with its publisher until it is full or closed, as it did before (`[EFF-48]`). Until now this held because the variable lived on, and now the runtime library sees to it.
- A program for a debugger still shows each variable until its block ends (`[PRG-76]`).

## What it does not do
- JavaScript has no counts. There, `bag = bag.added(item)` still copies. So the warning of `[EXP-07]` depends on the targets of the module: it comes for a page, and for a native program only where that one copies as well.
- An array deeper in others (`cube[0][0] = cube[0][0].push(item)`), one that was given away before, and a variable that a clause or closure shares and that a function changes are still copied. They keep their warning.
- `map.update(key, change)` copies an array that is the value, because the map still has it while `change` runs. This needs a place in the map that is empty for that long, also when `change` fails.
- The memory of an old object is no longer used for a new one. The pass that did this worked only outside of loops, and no program that we measured got slower without it.
