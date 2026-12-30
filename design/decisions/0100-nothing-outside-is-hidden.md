# 0100 — Nothing Outside Is Hidden

**Date:** 2026-12-30

**Status:** Decided. It is in `[TYP-26]`, `[TYP-39]`, `[TYP-102]`, `[TYP-103]`, `[PRG-298]`, and in the documentation of `Encode`. It takes the place of what records 0063 and 0098 say of the form of a variant.

## Context
What a value looks like in JSON, in a file, or in a setting was full of things that no code said:

- A variant became `{"type": "Paid", "values": [5]}`. Neither name stood in the program, and no other program would have guessed `values`.
- `Some(None)` became `{"some": null}`, and a `Map` with numbers as keys a list of pairs.
- Reading took more than writing gave: `"7"` as a number, `7` as a `Decimal`, a list of numbers as bytes, two forms of the same variant, `yes` and `1` for `true`.
- A name that no type had was dropped without a word, unless the call had `strict: true`.
- A field of CSV, a form, a query, and an environment variable could have JSON or YAML in it.
- A `Duration` was `1h 30m`, which only this language reads.

Each was meant to help. Together, nobody could say what a program sends or takes without a look at the compiler, and a mistake such as `prot = 80` changed nothing and said nothing.

## Choice
Whoever reads the type knows its form, and there is one form.

- **The tag is written:** `Codec(tag: "kind")`. A type with a variant that holds something does not compile without it, and the message shows the line to write. There is no usual name, because every program calls this field in another way: `type`, `kind`, `event`, `op`.
- **What has no form that others would expect cannot be derived:** a variant whose values have no names, an `Option` of something that can be `null`, and a map whose keys are no text, number, or name. The message says what to write in its place. `Other(String) as _` stays, because the text in it is the name itself.
- **Only what is written is read.** A text is no number. A list is no text of bytes. A whole number may still be written `5.0` or `5e0`, because JSON has one kind of number and other programs write it so.
- **A `Decimal` is a number**, as an `i64` is. No digit is lost on the way in this language, and it is what most programs send. JavaScript rounds long numbers, so `Quoted[T]` is a number in quotes, and stands in the type. The other way, a text for every `Decimal` and every `i64`, would have hidden the same thing at the other end: a reader of the type sees a number and the wire has a text.
- **A name that the type does not have is a mistake.** `unknown: Ignored` at the type says that it takes no notice of others. The type says it and not the call, because it depends on who writes the values, and a type is often read inside of another. It holds for this type alone, for the same reason. `strict` is gone.
- **Text media hold texts.** CSV, a query, and a form have no place for a record, and a program that tries is stopped at the first use, also without data. A list in a query is its name several times, and in a variable its values with commas between them. A map or a list of records stands in a file.
- **A `Duration` is ISO 8601 outside**, everywhere: in formats, settings, options of a command, and logs. `duration"1h 30m"` and the text for people stay.
- **A log is for people.** It has the names of the code and one simple form: `"Open"`, `{"Paid": 5}`. It takes every value, and nobody reads it back. A number there is a number with all of its digits: a field that is a text for some values and a number for others is one that no tool can search.
- **The table of forms has one place**, the documentation of `Encode`, which `asterion doc Encode` shows. The specification points at it.

## Smaller choices
- **A `tag` on a type whose variants all hold nothing is allowed.** The order was to refuse it. But programs of others send `{"kind": "closed"}` and nothing more, and a type that reads only the names of such messages needs it. With a tag the values are objects, and without one they are texts, so both are visible. It also means that the first variant that holds something never changes how the others are written.
- **`Ignored` has no quotes**, and the tag has some: what stands in quotes is seen outside, and what has none is about the program.
- **Calls between programs** (`deriving (Remote)`) say nothing of a tag, because no value of the program has one there: the name of the operation is in the path. An argument that the service does not know is ignored, so that a newer page can call an older service. The types of the arguments and results are types of the program and say for themselves what they take.
- **A query with a name that nobody knows is refused**, as everything else. A page that others link to gets names such as `utm_source`, so its type says `unknown: Ignored`, and a reader sees that it was thought of.
- **A row of a database ignores columns** that nobody asked for, and the documentation of `FromRow` says why: the program wrote the statement.
- **The JSON of `proto3`** is the form of others, with two ways to read bytes and long numbers. It stays as its makers say, and so does its `strict: false`, because its types are made from a file and nobody can write a word into them.
- **`NaN`** stays a text in JSON. It is what `proto3` does, and a `null` or a failure would be worse for whoever sends a measurement.
- **A `Set` takes a value twice.** A list with doubles is no other form, and what it means as a set is clear.

## What is given up
- A type that reads what others send has one more word in most cases. We looked at those of the library: OAuth, Docker, cloud storage, sessions, and the messages between programs of different versions need it, and nothing else does.
- `Paid(Decimal)` needs a name for its value before it can be sent. The name was missing for whoever reads the JSON too.
- Logs of whole `f64` have a point now: `millis=250.0`. Some tools take the kind of a field from its first value, and then lose what comes after the point.

## Reconsider if
- Most types of real programs that derive `Decode` say `unknown: Ignored`.
- Another format of ours needs a form that is neither in the type nor in the table.
