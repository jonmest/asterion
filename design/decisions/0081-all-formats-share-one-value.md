# 0081 — All Formats Share One Value, One Failure, and the Same Words

**Date:** 2026-12-23

**Status:** That an `i64` is a number in JSON is decided by the owner. The rest is proposed.

## Context
JSON, YAML, TOML, and CSV were four modules that grew one after the other. A number was an `f64`, so `9007199254740993` lost its last digit, `19.90` its zero, and TOML its difference between `1` and `1.0`. A date of TOML was a text. CSV had traits of its own, `FromCsv` and `FromField`, a reader that was fed by hand, and `CsvError`. A mistake in JSON was at `character 412`, one in YAML at `line 3, column 5`, and one in a type had no line at all. The public tests of YAML had 208 cases that failed, most of them the same few faults of a reader that went from line to line (`[PRG-67]`, before).

## Choice
**One `Value`** (`[TYP-56]`) **with a `Number` that keeps its digits** (`[PRG-141]`). A program that reads and writes a file of settings must not change what it does not know. We looked at an `f64` beside a `Decimal` variant: each program would need to know both, and `1e400` has none.

**Two numbers are equal if they are written the same.** `1` and `1.0` differ in TOML and YAML, and a comparison by worth would have to make a number of `1e999999999`. Who compares amounts has a `Decimal`.

**An `f64` is written with a point, also `1.0`.** Without it, a TOML file would have another type after it is written, and a reader of YAML too. JSON does the same, so that a `Value` is written in one way everywhere. A message of Protocol Buffers has `1`, as the makers of that format write it.

**`i64` and `u64` are numbers in JSON,** and are read from a number and from a text of digits. Everything but JavaScript reads them exactly, and most services write them so. A page of our own gets them as they are, because it reads JSON with our reader. Who writes for a script that uses `JSON.parse` takes a `String`.

**A `Decimal` stays a text.** An amount that a script or a spreadsheet rounds without a word is worse than one that it cannot add. It is read from both forms.

**Bytes are base64,** and not a list of numbers, which takes four times the space. The trait has a second function for many values at once, `encode_many`, which only `u8` writes itself. The language has no way to say "an array of `u8`" in an implementation, and does not need one for this. A list of numbers is still read.

**One failure** (`[PRG-142]`) **with every mistake, its line, its column, and its path.** Reading into a type knows only the path. So after a failure, and only then, the text is read once more for the lines and columns of these paths, and a text without a mistake pays nothing. `CsvError` and the three texts for a place are gone.

**A map with numbers or dates as its keys is read from an object too,** as in `{"1": "tea"}` or `80: web`, because JSON of others and files for Kubernetes have it so. It is still written as a list of pairs, whose keys keep their type.

**A missing field is called missing in one way:** `line 1, column 1: port: the field is missing`. The name is in the path, and not in the sentence too.

**`strict: true`** (`[PRG-143]`) is an option and not the default. A service must be able to add a field, and the reader of its answer cannot know when. For a file that a person writes, a wrong name is the most common mistake, and it has a suggestion.

**A name twice is a mistake in every format.** RFC 8259 leaves it open, and what a program does with it differs. This has been used to get past a check that reads the first one while the service takes the last one.

**The grammar of YAML, in one walk** (`[PRG-67]`). The indent is a value that the reader carries, as in the specification, and not a property of lines that are cut before. Of the 402 cases of the public suite, all but those with something that a `Value` does not have are read as they should be: a list or a map as a name, and a tag of another program. The files of others have both seldom, and a guess would lose something.

**`no` is written as `"no"`.** Our reader takes it for a text without quotes. Those of YAML 1.1, such as that of Python, do not.

**The writer of TOML can fail** (`[PRG-145]`) and says where. It was a panic, which a program that writes a value from outside could not see before.

**A stream of JSON is told what it reads** (`[PRG-144]`). `in_list: true` says that there is one list around all values. Without it, a file with one list of ten million elements would be one value. We looked at finding it out from the first character. Then a file with one line `[1, 2]` would mean something else than one with two such lines.

**Readers go by units** (`[PRG-140]`). A character of a text is found by going through all before it. Five functions that only the library can use give the unit at a position and the text between two. In JavaScript a unit has 16 bits, and the result is the same, because every character that means something in a format is below 128.

A value is given as soon as its end is there, and not when a certain number of bytes came. Otherwise a program that answers each value, and another one that waits for the answer, would both wait for ever. For this, the reader keeps what it knows of an open value (how many brackets are open, and whether it is inside of a string), so that parts of one byte take no longer than large ones.

**The header of CSV is compared with the type once.** A name that is missing is one mistake at the header, and not the same one for each of the first 50 rows. A name that is there twice is a mistake only if the type has it, because tables of others often have several columns without a use. With `strict`, as in the other formats, a column that the type does not have is one too.

**A tag of YAML is looked up where it stands,** and only the known ones are kept. Before, its whole name was made for each value, so that a line `%TAG` with 200 kB and 20,000 short tags took 4 GB.

**A number gets at most 100 zeros that are not written.** `1e999` is a `Number`, and no `Decimal`: with a thousand zeros, a list of 120 kB took 940 MB.

**`base64.decode` reads both alphabets,** because a program often does not know which one it gets, and no text is good in both with two meanings. A token is checked against the one form that is right, so that its text cannot be changed without its signature.

## What we looked at and left out
- *A trait for each format*, as `FromCsv` was. Each type of the library would need one more implementation for each format, and a program one more word in each `deriving`.
- *A reader that makes no `Value`* but fills the type while it reads, as `serde` of Rust does. It is about nine times as fast there. It needs a second form of `Decode` that takes a reader, for every type and every opaque type of a program. `Decode` can get such a form later without a change of programs that derive it.
- *Comments that are kept when a file is written again.* No program needs it now.
- *Tags as a value.* A tag names a type that a program has to know. There is no use for it that a field cannot have.

## Costs
Reading and writing 10 MB of JSON, 43,538 orders with nine fields, on a desktop that others used at the same time, so the smallest of 18 runs, in milliseconds. `serde_json` of Rust was measured in another hour, and is there for a comparison only:

| | Before | Now | `json` of Python 3.15 | `serde_json` of Rust |
|---|---|---|---|---|
| Text to a value without a type | 482 | 193 | 129 | 156 |
| A value to text | 107 | 111 | 82 | 36 |
| Text to records | 884 | 354 | | 66 |
| Records to text | 177 | 176 | | 33 |

A third of the time was a set of names that was made for every object with more than eight fields, and a call of the runtime library for each character. Now a set is made from 32 names on, and the code of the program reads a character itself. What is left is the `Value` between the text and the records: each field is an object in memory with its name. Rust makes none, see above. YAML reads 1 MB in 166 ms and writes it in 95, TOML in 186 and 51 (Python reads it in 230), and CSV reads 7.5 MB in 177, or in 470 into records (`csv.reader` of Python, which is written in C, in 95).

A stream of four million records needs 2.3 MB of memory. Reading one costs about twice as much as in a list, because each goes through the functions of the stream.

`asterion check` of a small program with JSON takes 252 ms and took 213, because there is more to check: exact numbers, places, `strict`, and streams. Without JSON, nothing changes. The implementations for `Date` and `Zone` are in the modules of these types, so that a program without dates does not check them.
