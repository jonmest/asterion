# 0115 — Maps Find Their Keys by Hashes

**Date:** 2026-12-30

**Status:** Decided. It is in `[TYP-30]`, `[TYP-61]`, `[TYP-91]`, and `[TYP-106]`. It takes the place of a part of [0079](0079-collections-and-text.md), whose tree is that of `SortedMap` now.

## Context
`Map` and `Set` were a tree in the order of the keys. For 50,000 texts, finding one took about four times as long as in a map by hashes, because each step down the tree compares a text that is far away in memory. Most programs only find, put in, and take out, and use the order when they show the result.

Record 0079 was against hashes for one reason: the order of a map by hashes is none, or that of adding, and then two equal maps look different. That does not hold if nobody ever sees that order.

## Choice
- **`Map` and `Set` find a key by its hash.** `SortedMap` and `SortedSet` are the tree of before, for programs that take the first or the last entry again and again, or that go through the same map more than a few times.
- **Nobody sees the order of the hashes.** Whoever goes through a map, prints it, compares it, encodes it, or makes an array of it gets the entries in the order of their keys. So the same program gives the same output each time, and equal maps behave the same.
- **A walk sorts, each time.** Nothing keeps the order for the next one: it would take half of the memory of the map again, and a write into a value that several tasks can have.
- **`first()` and `last()` are gone from `Map` and `Set`**, because each call would look at all keys. The message names `SortedMap`.

## A hash that cannot be wrong
Equal keys must have equal hashes, and the keys of a map are equal by `Ord`. A type can write `compare` by hand and say that two values are equal that look different, such as `Ada` and `ADA`. If the program had to write the hash as well, a mistake there would lose keys without a word.

So no program writes or sees a hash. `deriving (Ord)` writes it from the same parts as `compare`, and equal values have equal ones for that reason. **A key is found by its hash if its order was not written by hand anywhere inside it.** All other keys stay in their order, in the tree of a `SortedMap` inside of the map. They are found as fast as before, and always right. A reader does not have to know about hashes: a map asks for `Ord`, because it shows its keys in their order.

It has a second good side. The functions `compare` that people wrote are never called because two hashes happen to be alike, so a panic in one comes at the same place on every target.

- Numbers, texts, `Bool`, and `Char` are hashed by the runtime library.
- Tuples and `Array` belong to the language as well. No program can write their `Ord`, and no declaration has them that could derive it. So the library has their hash, which is what `deriving` would write.
- `Option`, `List`, `Decimal`, `Map`, and `Set` have an `Ord` written by hand in the library, and get no exception. `Option` declares `Some` before `None`, and the derived order would be the other way round. A derived `compare` of a `List` would call itself for each element, and a long one has no room for that on the stack of a browser.

## The tree
- **A leaf has up to 16 entries**, with one byte of each hash beside them. Eight bytes are compared at once, so a search looks at one key, and seldom at two. A small map is one leaf. A branch has up to 16 children, by four bits of the hash.
- **Both are ordinary objects with fields**, one for each node where there were three. What frees, shares, and checks objects knows nothing of maps.
- **First the place, then the change**, as in 0079: only finding a place runs code of the program. For that, leaves keep the hashes of keys whose hash is made by code of the program, 8 bytes each. Otherwise, splitting a leaf would have to ask for them in the middle of a change.
- **The map remembers how its keys are compared.** A loop over a map has no `K: Ord`, and a sort needs it. So the first entry brings the evidence, which is one word in the map. No signature changed.
- **A set has no room for values.**

## The hash is the same in each run
It is the usual way to take a random number for each run, so that nobody can send keys that all have the same hash and make a service slow. Here such keys do no harm. A leaf that is full is only split if a branch takes its keys apart, and there are at most six branches on a way. Keys beyond that go into the ordered tree. So the worst case is that of a `SortedMap`.

Without a random number, there is nothing that differs from run to run: not the number of objects, not a profile, and not which code a test reaches. Nothing has to be kept to play a run back.

Keys that were made for this purpose, against the ordered tree with the same keys. Nanoseconds and bytes for one entry:

| Numbers made so that | count | | add | find | remove | bytes |
|---|---|---|---|---|---|---|
| all go one way | 5,000 | ordered tree | 116 | 49 | 98 | 43 |
| | | hashes | 159 | 78 | 117 | 43 |
| each 17 part only at the last branch | 51,000 | ordered tree | 274 | 127 | 197 | 32 |
| | | hashes | 140 | 30 | 68 | 22 |
| the same, and one more leaves at each branch | 57,000 | ordered tree | 306 | 148 | 232 | 31 |
| | | hashes | 183 | 37 | 99 | 75 |

The last one is the worst for memory that we could make: 2.4 times as much, for keys that a sender has to look for one by one.

## JavaScript
A page keeps the tree of before under both names. Nobody can see the difference, and no page gets larger for hashes that it does not need: they are left out of the program.

## What we did not choose
- **A flat table**, as Rust and Go have. It finds a key in 10 to 26 ns, and copies everything if somebody keeps an old version.
- **CHAMP**, which has entries in its branches. It finds texts faster in a map of a million, and adds 1.4 to 3 times slower below that. A small map would need a second form.
- **A trait `Hash`.** Every generic function with a map would need a second bound, and a type two implementations that have to fit together.
- **A function `hash` that a type writes beside `compare`.** See above.
- **An order by when a key was added**, as in Python and JavaScript. Then two equal maps look different.

## What it gave
Nanoseconds for one entry in the runtime library alone, before and after, and bytes for one entry. The machine had other work, so small differences mean nothing.

| | find | add | remove | bytes |
|---|---|---|---|---|
| 8 numbers | 6 → 10 | 97 → 47 | 45 → 32 | 36 → 28 |
| 1,000 numbers | 46 → 16 | 172 → 73 | 106 → 69 | 34 → 33 |
| 50,000 numbers | 122 → 38 | 260 → 94 | 193 → 99 | 31 → 29 |
| 1,000,000 numbers | 320 → 144 | 461 → 203 | 410 → 231 | 31 → 37 |
| 1,000 texts | 100 → 24 | 230 → 77 | 158 → 74 | 32 → 33 |
| 50,000 texts | 306 → 62 | 451 → 117 | 355 → 121 | 31 → 29 |
| 1,000,000 texts | 988 → 163 | 990 → 230 | 862 → 248 | 37 → 37 |

The bytes swing with the size, between 26 and 49 for a map, as leaves fill up and split at about the same time. A set takes 17 to 38, and took 31 to 36.

## Costs
**Going through a map is much slower**, because the entries are sorted each time. A loop in a compiled program, in nanoseconds for one entry:

| entries | numbers | texts such as `key 123` |
|---|---|---|
| 8 | 9 → 12 | 16 → 46 |
| 1,000 | 4 → 11 | 4 → 57 |
| 50,000 | 5 → 15 | 5 → 121 |
| 300,000 | 5 → 40 | 4 → 228 |
| 1,000,000 | 5 → 51 | 5 → 234 |

So what counts is how often a program goes through a map that it built. The time for building one, finding each key once, and going through it, as a part of the time before:

| walks | 1,000 numbers | 50,000 numbers | 300,000 numbers | 1,000 texts | 50,000 texts | 300,000 texts |
|---|---|---|---|---|---|---|
| 1 | 0.30 | 0.38 | 0.48 | 0.32 | 0.37 | 0.38 |
| 4 | 0.45 | 0.49 | 0.53 | 0.57 | 0.79 | 1.01 |
| 16 | 0.60 | 0.85 | 1.32 | 2.08 | 2.51 | 2.11 |

With texts as keys, a `SortedMap` is faster from about five walks on, and with numbers from more than ten on, or never for small maps.

- Numbers are sorted by their bytes and not by comparing them. Texts are sorted by the eight bytes after what all of them begin with.
- `filter`, `map_values`, and `==` sort as well, and take 2 to 6 times as long. A function without effects would not need the order, but the library cannot ask whether it has any.
- `group_by` and `count_by` with numbers as keys take about twice as long, because sorting numbers was fast.
- Each program has about 70 KB more, of 4.3 MB.
- The debugger has to know the tree and to sort. It does so as `deriving (Ord)` does, and shows keys whose order is written by hand after the others.
