# 0075 - A Variant for Everything Else

**Date:** 2026-12-23

## Context
A topic has twenty kinds of messages, and a program reads three. Until now, a kind that its type does not have was the same failure as a broken message: ``type: there is no variant `...` ``. But the first is to be left out, and the second is for a person to look at. The same happens when a newer server sends a new status to an older client. The way around it was to read the name first from a `Json`, and then the type.

What others have, and how it fails people:

| | What it is | What goes wrong |
|---|---|---|
| Rust, `#[serde(other)]` | A variant for every other tag | It can hold nothing, also not the name, and many people have asked for more. When it is written, the name of the variant itself comes out, so what was read as `purple` is sent on as `Other` |
| Rust, `#[serde(untagged)]` on the last variant | A variant that is tried if nothing before it fits | It also takes a tag that is known, with fields that are wrong: the mistake is gone |
| Protocol Buffers | An enum keeps the number that it does not know. In older files the field looks as if it was not set, and the number is kept elsewhere | A list loses its order when it is written again. In Java and Kotlin the name for it is `UNRECOGNIZED`, and setting a field to that throws |
| Kotlin, `coerceInputValues` | The default value of the field stands in for a value that is not known | It is a setting of the reader, far from the type, and nobody can tell that something else came |
| Swift | Nothing. People write `init(from:)` by hand, often with a case that holds the text | The enum loses its short form for the sake of one case |

## Choice
- **`| Other as _`, the last variant.** `as` gives a name for the outside (decision 0063), and `_` is everything else in a pattern already. No new word is needed, and the type says it itself, so that every format does the same.
- **It takes only a name that is not known.** A known name with wrong fields, and a value without a name, stay failures with their place. This is the reason why the variant exists.
- **It holds nothing, or the name as a `String`.** The name is what somebody wants in a log. `as _` stands at the end, after what the variant holds, because it is not a name but says what the whole variant is for.
- **What would be written differently from how it was read cannot be written.** `Other as _` has lost the name. In a type with fields, `Other(String) as _` has lost the fields, and the next program would take what is left for a broken message. Both are errors at `deriving`, and say what to do. A type whose other variants hold nothing keeps everything, so it can be written, and stays a text.
- **Options of a command refuse it.** The help lists the choices, and another word is a mistake of the person who typed it. Settings take it, because they are read through `Decode` as files are.
- **The comparison of two versions of an API knows it.** A new variant is no break for a caller that takes all others.

## What we did not choose
- **The fields as well, as in `Other(Json) as _`.** It would allow writing such a message again, but DynamoDB has another type for it, and a program that needs the fields can read a `Json` first and then the type.
- **A variant with a field for the name, `Other { name: String } as _`.** Two ways for one thing, and `name` looks like a field of the message.
- **A setting of the reader.** The same type would be read in two ways.
- **Leaving out unknown elements of a list.** Then nobody notices that something was there.

## What it costs
- A misspelled name is no failure any more for a type with such a variant. That is what the writer of the type asked for.
- With `Other as _` as the key of a `Map`, all unknown keys are one, and the last value wins. `Other(String) as _` keeps them apart.
- A type of an API between two programs is written and read, so it can have the variant only if all others hold nothing.

## Reconsider if
- Programs pass messages on that they do not know. Then the whole value is needed.
- An API needs a sum type with fields that an older caller can read after it gets a new variant.
