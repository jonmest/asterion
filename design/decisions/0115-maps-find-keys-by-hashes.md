# 0115 — Maps Find Their Keys by Hashes

**Date:** 2026-12-30

**Status:** Decided. It is in `[TYP-30]`, `[TYP-61]`, `[TYP-91]`, and `[TYP-106]`. It takes the place of a part of [0079](0079-collections-and-text.md), whose tree is that of `SortedMap` now.

## Context
`Map` and `Set` were a tree in the order of the keys. For 50,000 texts, finding one took about four times as long as in a map by hashes, because each step down the tree compares a text that is far away in memory. Most programs only find, put in, and take out, and use the order when they show the result.

Record 0079 was against hashes for one reason: the order of a map by hashes is none, or that of adding, and then two equal maps look different. That does not hold if nobody ever sees that order.

## Choice
- **`Map` and `Set` find a key by its hash.** `SortedMap` and `SortedSet` are the tree of before, for programs that take the first or the last entry again and again, or that go through a map after each key that comes or goes.
- **Nobody sees the order of the hashes.** Whoever goes through a map, prints it, compares it, encodes it, or makes an array of it gets the entries in the order of their keys. So the same program gives the same output each time, and equal maps behave the same.
- **The first walk sorts, and the map keeps the order.** A map never changes for whoever has it, so its order stays right for its whole life. People go through maps all the time, and nobody should have to know that a map sorts. See "The order of the entries".
- **A map with up to 16 entries is always in order.** Most maps are small.
- **`first()` and `last()` are gone from `Map` and `Set`**, because each call would look at all keys. The message names `SortedMap`.

## A hash that cannot be wrong
Equal keys must have equal hashes, and the keys of a map are equal by `Ord`. A type can write `compare` by hand and say that two values are equal that look different, such as `Ada` and `ADA`. If the program had to write the hash as well, a mistake there would lose keys without a word.

So no program writes or sees a hash. `deriving (Ord)` writes it from the same parts as `compare`, and equal values have equal ones for that reason. **A key is found by its hash if its order was not written by hand anywhere inside it.** All other keys stay in their order, in the tree of a `SortedMap` inside of the map. They are found as fast as before, and always right. A reader does not have to know about hashes: a map asks for `Ord`, because it shows its keys in their order.

It has a second good side. The functions `compare` that people wrote are never called because two hashes happen to be alike, so a panic in one comes at the same place on every target.

- Numbers, texts, `Bool`, and `Char` are hashed by the runtime library.
- Tuples and `Array` belong to the language as well. No program can write their `Ord`, and no declaration has them that could derive it. So the library has their hash, which is what `deriving` would write.
- `Option`, `List`, `Decimal`, `Map`, and `Set` have an `Ord` written by hand in the library, and get no exception. `Option` declares `Some` before `None`, and the derived order would be the other way round. A derived `compare` of a `List` would call itself for each element, and a long one has no room for that on the stack of a browser.

## The tree
- **A small map is one leaf in the order of the keys.** A search looks at three or four keys, which takes no longer than a hash, for numbers and for texts. The 17th entry makes a tree of it. If a map shrinks to one leaf again, it is put in order, except for keys that only code of the program can compare: taking out a key runs none.
- **A leaf of the tree has up to 16 entries**, with one byte of each hash beside them. Eight bytes are compared at once, so a search looks at one key, and seldom at two. A branch has up to 16 children, by four bits of the hash.
- **A key and its value are next to each other.** So who finds a key has its value, and a walk in the order of the keys goes to one place in memory for each entry and not to two.
- **Both are ordinary objects with fields**, one for each node where there were three. What frees, shares, and checks objects knows nothing of maps.
- **First the place, then the change**, as in 0079: only finding a place runs code of the program. For that, leaves keep the hashes of keys whose hash is made by code of the program, 8 bytes each. Otherwise, splitting a leaf would have to ask for them in the middle of a change.
- **The map remembers how its keys are compared.** A loop over a map has no `K: Ord`, and a sort needs it. So the first entry brings the evidence, which is one word in the map. No signature changed.
- **A set has no room for values.**

## The order of the entries
A map that is not small has a field for the order of its entries: for each one the number of its leaf and the position there. That takes 2 bytes for each entry, and 4 in a map with 4,096 leaves or more, which has about 20,000 entries. It is not there before the first walk.

- **It is given back** with the map, or when a key comes or goes. Another value for a key that is there changes nothing, also if the map is copied for it. `map_values` gives a map with the same nodes, which shares the order.
- **If several tasks have the map**, each can find out the order at the same time. The first one puts it into the field in one step, and the others throw theirs away, also from the counts of objects. Which task is first changes nothing that a program sees.
- **A loop gets 28 entries at a time**, in one object that has a reference to the map. As long as it is there, the map stays as it is. So the loop reads keys and values without counting references to them, which would touch each text.
- **A map that is walked once** keeps its order in vain. That is a tenth of its memory. To wait for the second walk would mean to sort twice.
- **A loop that adds a key and walks, each time**, sorts each time, as it would if nothing was kept.

**A map that stays as it is keeps its entries next to each other** (`walks/lined.rs`, 31 December). To find an entry through its place takes a loop three times as many instructions as to read the next one of an array. So a loop that came to its end leaves a note in the map. The next loop through the same map writes all keys and values into one array, which the map keeps, and later ones only read that.

- **It takes 16 bytes for each entry**, so a map gets it only in its second loop from start to end. A map that changes in between, or whose loops stop early, never has it.
- **Every change of the map throws it away**, also another value for a key. Nobody writes a value twice. All changes in place go through one function (`own_map`), which does that, and a copy of the map begins without it.
- **The keys and values in it have no references of their own.** They are those of the leaves, which nobody changes while the map stays as it is.
- **A small map has this form already**, if its leaf has only keys and values. There, each loop reads the leaf itself.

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
Nanoseconds for one entry in the runtime library alone, before and after, in turns. The machine had much other work, which makes everything slower and small differences meaningless: in a quieter run, finding one of 8 numbers took 7.0 and 7.6.

| | find | add | remove |
|---|---|---|---|
| 8 numbers | 12 → 17 | 133 → 96 | 87 → 57 |
| 16 numbers | 11 → 15 | 121 → 81 | 82 → 58 |
| 24 numbers | 14 → 22 | 127 → 145 | 90 → 127 |
| 1,000 numbers | 81 → 27 | 272 → 152 | 177 → 144 |
| 50,000 numbers | 179 → 56 | 450 → 199 | 326 → 196 |
| 1,000,000 numbers | 519 → 220 | 901 → 404 | 808 → 444 |
| 8 texts | 28 → 31 | 158 → 113 | 110 → 74 |
| 16 texts | 39 → 39 | 182 → 122 | 111 → 77 |
| 24 texts | 43 → 32 | 208 → 186 | 122 → 142 |
| 1,000 texts | 149 → 37 | 382 → 161 | 278 → 154 |
| 50,000 texts | 481 → 120 | 715 → 224 | 586 → 213 |
| 1,000,000 texts | 1,416 → 315 | 1,536 → 436 | 1,439 → 452 |

With 16 texts, a search in their order takes as long as one by hash, so that is the right limit for them. For numbers, it could be higher.

An entry takes between 25 and 45 bytes in a map, as leaves fill up and split at about the same time, and took 31 to 37. In a map of 8 it takes 28, and took 36. In one of 17 to 30 it takes up to 46. The order adds 2 to 4 bytes.

## Costs
Programs in turns, as a part of the time before. To build means to add each key, or `Map.from_array`. The machine had much other work, so a value can be another one in the next run: `from_array` of 1,000 numbers with one walk took 0.89 in one and 1.42 in this one.

| | 8 | 16 | 1,000 | 50,000 | 300,000 |
|---|---|---|---|---|---|
| numbers: add all, walk once | 0.60 | 0.66 | 0.61 | 0.38 | 0.79 |
| numbers: add all, walk 16 times | 0.65 | 0.63 | 0.88 | 0.71 | 1.20 |
| numbers: `from_array`, walk once | 0.57 | 0.70 | 1.42 | 0.87 | 1.00 |
| numbers: `from_array`, walk 16 times | 0.60 | 0.66 | 1.85 | 1.35 | 2.27 |
| texts: add all, walk once | 0.65 | 0.61 | 0.65 | 0.50 | 0.57 |
| texts: add all, walk 16 times | 0.64 | 0.70 | 0.79 | 0.68 | 1.03 |
| texts: `from_array`, walk once | 0.57 | 0.68 | 0.68 | 0.65 | 0.74 |
| texts: `from_array`, walk 16 times | 0.63 | 0.68 | 1.03 | 0.83 | 1.28 |

- **A later walk through a large map is slower than before**, because the entries are not next to each other. With 300,000 entries it takes 9 to 50 ns for each, and took 6. With 1,000 it takes 5 to 9, and took 3 or 4. How long depends on how much of the cache of the processor other programs use. From the second loop on, a map that stays as it is has them next to each other now.
- A map of 17 to about 30 entries is a tree already, and takes up to 1.5 times as long to build and to walk.
- `filter` takes up to twice as long, `==` with numbers up to 2.5 times, and with texts up to 1.3 times.
- `map_values` takes up to 7 times as long for a large map with texts, 260 ns for each entry in place of 46. It makes new leaves, which need a reference to each key. The sorted tree has its keys in arrays of their own, which both maps share.
- `group_by` and `count_by` take about twice as long for many different numbers, and about as long as before or less for texts.
- Each program has about 120 KB more, of 4.4 MB.
- The debugger has to know the tree and to sort. It does so as `deriving (Ord)` does, and shows keys whose order is written by hand after the others.
