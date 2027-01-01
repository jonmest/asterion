# 0140 — An Object Header in One Word

**Date:** 2027-01-01

**Status:** decided. It is about the native target, and goes on from [0128](0128-making-and-freeing-an-object-asks-nothing.md).

## Context
Every object began with three words: a 64-bit count, a 64-bit shape word, and a mask word. A
pair therefore took 40 bytes with the eight-byte size classes, and a record of four fields took
56. Most objects have few fields and never need the space that the three words take.

## Choice
**A small object has one header word, and its fields begin after it.** The header word has the
count in its high 32 bits and the rest in its low 32 bits: 3 bits for the kind, 16 for the variant,
9 for the number of fields, and 4 bits of mask for the first four fields (`HEADER_MASKED`). Further
mask words follow the fields for fields from four on (`MASKED` = 64 each).

- **A count of 32 bits that does not fit stays for ever.** An owner's count that reaches
  `MOST_REFERENCES` and a shared count at its smallest negative value are never changed again, so
  the object is not freed. The runtime helpers and the inline count changes of compiled code keep
  those values.
- **Larger objects keep a word before the header.** An object with more than `MAX_FIELDS` (511)
  fields stores its full shape in the word before its header and asks the allocator for it with
  `WIDE_ALLOC`. Its fields still begin right after the header. Static objects, runtime-created
  objects, and compiled objects all use the same layout.
- **Text and arrays keep their extra words.** Text keeps its shape word at offset 8, its length at
  16, and its bytes at 24. An array keeps its shape word at 8, its length at 16, its element
  address at 24, and its own elements at 32. Their first word is the same header word with the
  count and kind.
- **Freeing uses a stack, not the count word.** `Left` keeps the first 16 objects on the stack and
  the rest in a vector. This replaces the list through the count words. The allocator's free blocks
  still use the first word of a block, which is now the header word (or the word before a wide
  object), once the object is gone.

## What it gives
With the eight-byte size classes of [0128](0128-making-and-freeing-an-object-asks-nothing.md) and
the step of eight bytes landed before this record:

| Object | Before | After |
|---|---:|---:|
| no fields | 24 | 16 |
| one field (`Some`) | 32 | 16 |
| two fields (pair) | 40 | 24 |
| four fields (tree node) | 56 | 40 |

The reader of any object header is `objects/header.rs` and the constants in `asterion-abi`.

## What it costs, and what remains
- A field access still uses a constant offset (`FIELDS` = 8), and a variant tag is read from the
  header word with a shift of 3 instead of 16. The inline count changes load and store the header
  word and add to or subtract from its high half, so they leave the shape bits untouched; shared
  changes use one atomic word operation.
- The free traversal of an unchecked release uses a vector for chains longer than 16 objects,
  where it used no other memory. This is a cost to revisit with a link in a field word.
- The fetch of an object's shape for text and arrays still reads a legacy shape word, and the
  array head remains 32 bytes; shrinking them is left for a later step.
