# 0079 — Collections and Text

**Date:** 2026-12-23

**Status:** decided, as a part of the new library (0074). The tree is that of `SortedMap` and `SortedSet` since [0115](0115-maps-find-keys-by-hashes.md), and `Map` and `Set` find their keys by hashes. Rules: `[TYP-49]`, `[TYP-60]` to `[TYP-62]`, `[TYP-90]` to `[TYP-92]`, `[TYP-94]`, `[PRG-51]`.

## Maps are trees with wide nodes, and change in place
A map was a balanced tree with one entry in each node, written in Asterion. Each change made about 20 new nodes for a million entries, on both targets, and each comparison went through two calls. One insertion took 1.9 µs, eight times as long as in the `BTreeMap` of Rust.

- **The tree.** A leaf has at most 32 keys and their values in two arrays, a branch the same number of children with a key for each. The types are declared in `std/core/map`, and everything but four functions is written there: a node is an ordinary value, and what frees, shares, and checks values knows nothing of maps.
- **Finding, putting in, taking out, and going to the next leaf** are functions of the runtime library, once in Rust and once in JavaScript. Asterion alone does not get as far: a function cannot change what it gets in place, because it does not know who else has it, and a comparison of two numbers through `Ord` was a call of a call.
- **A node that gets too long is cut in the middle**, but at the end of the map it stays full, because keys often come in their order. Only there: with keys that come backwards behind a full leaf, each would get a leaf of its own.
- **First the place, then the change.** `map_find` gives the place of a key as one number, the way from the root in five bits for each branch. Only it runs code of the program. `map_put` and `map_without` follow the place and cannot fail. So a map that is changed in place is never seen half changed, also not after a panic in a request.
- **In place** as for arrays (0022). The pass that finds `items = items.push(x)` only knows built-in functions. So the code of `insert`, `update`, and other functions of the library that end in such a change is put into the step first: `map = map.insert(key, value)` becomes `let place = map_find(map, key, compare)` and `map = map_put(map, place, key, value)`. The same is done for each field of a record that a step changes, as in `state = { ..state, seen: state.seen.insert(key), count: state.count + 1 }`. It is only done for the variable that gets the new value: in `one = other.insert({ .. })`, the arguments could change `other` before it is read. In a closure, which other closures can call, a call without effects changes the variable only through a closure that it gets, because such a closure is in no other value (`[MODE-20]`). Native programs change a node if it has one reference and everything above it has one. JavaScript has no counts: a map that only one variable can reach has an object of its own, its `owner`, and may change the nodes that have the same one.
- **Loops** are written as loops over the arrays of the leaves in Core, for both targets. Each target had its own search for the form of a `for`, and now they share one.

Nanoseconds for one entry, keys in no order, the best of several runs on a machine with other work:

| | Rust | Python | native before | native now | browser before | browser now |
|---|---|---|---|---|---|---|
| insert, 1,000 numbers | 62 | 110 | 847 | 277 | 616 | 253 |
| insert, 1,000,000 numbers | 245 | 316 | 1,919 | 653 | 2,826 | 824 |
| insert, 1,000,000 texts | 1,080 | 364 | 2,856 | 1,539 | 8,511 | 3,774 |
| get, 1,000 numbers | 42 | 67 | 160 | 91 | 153 | 162 |
| get, 1,000,000 numbers | 239 | 257 | 941 | 503 | 878 | 705 |
| get, 1,000,000 texts | 1,102 | 262 | 2,092 | 1,575 | 4,070 | 3,605 |
| remove, 1,000,000 numbers | 270 | 215 | 2,337 | 648 | 2,823 | 714 |
| a loop, 1,000,000 numbers | 15 | 116 | 90 | 14 | 516 | 142 |

For large maps the time goes into memory that the processor does not have at hand, as in Rust. For small ones it goes into the calls around the search. Python is faster with texts because it finds a key by its hash; it has no order.

## Changes in branches, and several in one step
`items = if c { items.push(x) } else { items }` and `items = items.push(x).push(y)` are what people write first, and copied the array each time. The library did the second in `regex.replace`, which took 20 s for a text of 80 kB with 20,000 matches, and takes 20 ms now. Before the pass looks for changes, it gives the variable its value in each branch, writes `push(x).push(y)` as `concat([x, y])`, and makes two steps of `items.take(n).push(x)`. What is added is calculated before the first change, so a panic there leaves the array as it was. A chain with a change that can panic itself, such as `set`, still copies, and has the warning of `[EXP-07]`.

## Numbers and texts are compared without a call
The runtime library got a function that compares two values, and called it for each pair. The compiler now marks the closure of `compare` for numbers, characters, and texts, and the runtime library compares these itself: for maps, `sort`, and what sorts by a key. Sorting 300,000 numbers takes 8 ms, and took 82 ms. The mark is the tag in the shape of the closure, which was always zero. In JavaScript such a function has another one as its property `sign`, which gives a number and makes no `Ordering`.

## A text that grows
`text = "${text}${more}"` copied the text each time. It is the first thing that everybody writes, and the library did it too. A native text that only the variable can reach now gets room for more, as an array does. JavaScript did this already. A type to build texts with, as in Java, would be a second way.

## Large arrays and texts are copied as fast as their bytes move
Each copy of more than 32 KiB took ten times as long as moving the bytes. The `malloc` of musl gives such a block back to the system when it is freed, and the system fills each page of the next one with zeros: 40 of them for an array of 20,000 elements. The runtime library now keeps the eight blocks above 32 KiB that were freed last, of at most 4 MiB each, and gives one to the next request that needs at least half of it. 20,000 rounds of `items = items.skip(1)` take 0.05 s, and took 1.3 s.

- **Larger size classes** in the slabs would have kept every block for good, and a service that once got many large requests would never give their memory back. Now that is 32 MiB at most.
- **Another allocator**, such as mimalloc, is a new dependency for one kind of block (0027).

## The functions
- **`Iter` gives everything that needs only the next element.** `List` had 38 functions of `Array` again; it has six now, needs an import, and is for code that takes a value apart. `Set.map` gives an array.
- **`_by` takes a key** and calls it once for each element, so it can have effects and fail. `sort_with` takes a comparison, which is pure: no program needed another one, and the runtime library cannot wait in the middle of a sort.
- **No twins with `checked_`** for arrays and texts. An `if` says the same, and the compiler warns where a value from outside was not looked at (`[TYP-65]`).
- **A setting is named**, as in every function with a default value: `"7".pad_start(3, fill: '0')`.
- **White space is that of Unicode.** `trim` left a space that does not break a line, which people paste from web pages, and the name was not equal to the same one without it.
- **What people see as one character** is not promised. Its rules change with each version of Unicode and need tables that every program would have. `[TYP-49]` says so, and nothing is called `len`.
- **A value in the `style` of `html"..."`** is a word or a number, or becomes `invalid`. With any text, somebody who writes a name could add rules, such as one that covers the page or loads a picture. A panic would forbid `width: ${percent}%`, which is harmless and common.

## What we did not choose
- **A hash map.** It is faster for texts, but its order is none, or that of adding, and then two equal maps look different. The order of the keys is part of the language (`[TYP-61]`).
- **A map as a type of the runtime library.** Its values would need their own code for freeing, sharing, checking, and showing in the debugger, twice.
- **Functions that take over what they get**, so that any function could change it in place. That would be the general way. It changes how every function is called, and `[EXP-07]` allows it at any time.
- **Patterns of `regex` in a browser** through the engine of JavaScript: it can take exponential time (0043).

## Costs
- The code of maps is there twice, 330 lines in Rust and 200 in JavaScript. Tests compare both with models in Rust and Python by random programs.
- In a browser, `map.update(key, fn(old) old.unwrap_or([]).push(item))` copies the array in the map each time, because the map has it while the function runs. `items.group_by(key)` does not. A native program takes the value out of the map first, if nobody else has the map: `update` finds the place of the key, holds the map (`map_hold`), takes the value out (`map_take`), and puts the new one there (`map_put`). An empty array that is never freed is in the place meanwhile, so a map that goes away because the function failed needs no special care. The step that `update` is a part of has only the map in its variable or field. So the simplifier of native code (`passes/first/taken.rs` of `asterion-mir-simplify`) lets the value leave it there. A map in a local of its own is held: if the program can still need it, such as after a failure, two have it, and the array is copied. In `state.groups = state.groups.update(..)`, the fields of `state` are locals, so this holds for a field too. A map in the variable that a closure or a clause shares, or in an element of an array, is taken out of there before the value leaves it. That is right only while no other code runs: if the function of `update` calls something that the compiler does not put in its place, the array is still copied.
- A map in a record in an array, as `rows[i].seen = rows[i].seen.insert(x)`, copies the nodes on the way to the key.
