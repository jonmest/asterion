# 0138 — A Text Is Copied Once at Most

**Date:** 2026-12-31

**Status:** decided, and built in part. It is about the native target. Later steps are added here when they are built.

## Context
Values never change, so nobody has to copy one to be safe. Texts were copied all the same, and not once: the body of a request became an array of bytes, then memory of the runtime library, then a text, and then the texts in a record. An answer went the same way back, and a file that was read as a text was copied five times. An array of `u8` takes eight bytes for each, so some of these copies were eight times as large as the text.

A copy of 100 bytes takes about 6 ns, which is little beside the object that a piece of a text needs anyway. So the last copy matters least. What costs is all that came before it.

## Choice
**The bytes of a text go to where they stay, and are copied from there only for a reason.** The reasons are: a small piece would keep something large alive, the bytes are a secret, a library in C keeps what it gets, or they came into a buffer that is used again.

**What is built:**
- **JSON is written into its text.** That text is an object of the program from the start and gets twice the size when it is full. A long part gets an eighth more room than it needs, because something comes after it, if only the sign that ends it. If the text is at most half as large as its object at the end, it is copied once more, so that a short one does not keep room for nothing. The room that is left is used if the program adds something.
- **A text from a database is one of the program at once.** Rust code has it first, as `HeldText`, also on another thread. Nobody else has a reference meanwhile, so its count needs no atomic steps. It does not count as an object of the program until the program has it: one that is on its way when a program ends was not forgotten.
- **What is added to nothing is the result,** and so is one text that is joined. Most files and bodies come in one part.

**What comes next:** a text becomes the same object as an array of bytes, with one bit that says that they are UTF-8. Then text to bytes copies nothing, and the way back only looks. That needs arrays with elements of one byte, and parts of arrays ([0121](0121-an-array-knows-where-its-elements-are.md)).

## What we looked at
- **Writing JSON into memory of each thread that is used again.** It needs no growing, but one copy at the end, and what one request wrote stays in memory for the next one.
- **Calculating how long the text gets first.** Numbers would be written twice.
- **Sharing the texts from a database between threads from the start.** Then each use of them in the program would take atomic steps for as long as they live.
- **A counter in each function that copies.** It asks a question at each copy of a few bytes, also in programs that count nothing. The bytes of new objects say the same, because what is copied nearly always ends in one.

## How it is checked
A test runs a program with a text of 1,000 bytes and with one of 9,000, and compares the bytes of the objects that both made (`counts/copies.rs` of `asterion-cli`). So it says how many bytes each byte of a text costs, whatever the program makes besides:

| Way | Before | Now |
|---|---|---|
| a file read as a text | 18 | 9 |
| a record to JSON | 1, and up to 3 in memory of the runtime library | 1.1 |
| a record to JSON as bytes | 9 | 9.1 |
| an array of one text joined | 1 | 0 |
| bytes of JSON to a text in a record | 2 | 2 |
| a text to bytes | 8 | 8 |
| bytes to a text, a piece of a text, a line | 1 | 1 |

What goes into memory of the runtime library is not in these numbers yet. A field of a row was such a copy, and is now copied once and not twice.

## How long texts are
Short texts could be in the word that refers to them, without an object. Whether that is worth a question at each count of each object depends on how many there are. So `ASTERION_COUNT_TEXTS` counts them (`docs/2-compiler.md`):

| | Texts | Up to 7 bytes | 8 to 16 | 17 to 32 | More |
|---|---|---|---|---|---|
| Native tests of 29 examples | 145,000 | 53 % | 22 % | 12 % | 13 % |
| Native tests of the packages | 39,000 | 49 % | 23 % | 19 % | 10 % |
| 17 benchmarks | 154,000 | 65 % | 10 % | 8 % | 17 % |

This shows only how we write programs, so it decides nothing alone. It is enough for a trial, after the form of texts has changed.
