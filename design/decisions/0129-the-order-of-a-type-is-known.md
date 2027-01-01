# 0129 — The Runtime Library Knows the Order of a Type

**Date:** 2026-12-31

**Status:** decided. It is about native programs, and goes on from [0079](0079-collections-and-text.md) and [0115](0115-maps-find-keys-by-hashes.md).

## Context
A map finds a key by its hash, and compares it with one that is there. A sort compares elements again and again. For numbers and texts the runtime library does this itself. For everything else it called the program: once for the hash, and once for each key that it looked at. Each call looked up a function in the evidence for `Ord`, noted for the profiles where it came from, and got back a variant of `Ordering`, which is an object. Finding a record of two numbers among 1,000 took 88 ns, and 22 ns in a model where hash and comparison were written for its two fields.

Nearly all types of keys have a derived order. Then nobody wrote anything that has to be called: the order follows from the fields.

## Choice
**The program describes the order of a type, and the runtime library follows it.** The description is a static object. For a record, a tuple, or a variant it has the order of each part, in their order. For a type with variants it has one such description for each, and for an array that of its elements. The order of a part is a number for what the runtime library compares itself (`Order` of `asterion-abi`), or another description.

- **Which types.** Those whose order nobody wrote by hand, anywhere inside. This is the rule that `[TYP-91]` has for the hash, and it is found in the same way: only the compiler and the library write the function for the hash.
- **Not a type that contains itself.** A long list would need as many calls inside each other. Its order is called as before, on the stack of the program, which says when it is full.
- **Where it is used:** in maps, sets, sorted maps and sets, and in everything that sorts.
- **In generic code as well.** Evidence for `Ord` that is known before the program runs has the order as its last field. So a function with `K: Ord` passes it on without knowing it.
- **A map keeps no hashes of such keys** any more, because it can make them again. That is 8 bytes for each entry.

**A record with one field** whose value is one word has the tag `ORDER_OF_FLAT`: its first field is the number that the hash starts with, and its second the order of the one part, which is the word itself or the object that it is. So the runtime library compares and hashes it without an object of the record to read fields from.

**A record or tuple of two scalar fields** takes two words and has the tag `ORDER_OF_FLAT2`: its first field is the number that the hash starts with, its second the order of the first word, and its third the order of the second word. Inside another object or an array it counts as two words, so the order descriptions of the parts after it start two words later, and a wide array of such values is compared and hashed in steps of two words.

**The results are the same.** The order is that of the derived `compare`, and the hash that of the derived function, bit by bit. No code of the program ran before that anybody could have noticed: a derived order has no effects.

**`f32` has an order of its own now** (`Order::Single`): it is compared and hashed as the same number as `f64`. Before, it was called.

## What it gives
Measured on a busy machine, the least of many turns, with 0128 on both sides (1 is the time before):

| | Time |
|---|---|
| Sort records of two numbers | 0.65 |
| Sort values of a type with variants, or by a pair | 0.6 |
| Sort records with a text | 0.75 |
| Make a set of pairs, of records with a text | 0.5, 0.7 |
| Find a record in a map of 1,000 and of 40,000 | 0.75, 0.9 |
| Group 50,000 records by two of their fields | 0.88 |
| Walk through a grid whose places are keys | 0.93 |

The model had promised more for the last two. There, making the key and its hash is a larger part of the time than comparing it, and the map keeps no hash that it could compare first.

## What we looked at
- **Code for each type,** a function to find a key in a map of this type. In a model it takes 19 ns where one function for all types, which reads how many fields there are, takes 23. That does not pay for a copy of these functions for each type of key.
- **Keys that lie in the map itself** and not in an object. In the same model, that saves another 3 of 22 ns with 1,000 keys and 9 of 62 with 40,000. It saves more in memory, and can come later: a description says already how many words a key has.
- **Only records of numbers.** It would be simpler by some 50 lines, and leave out every key with a text.
