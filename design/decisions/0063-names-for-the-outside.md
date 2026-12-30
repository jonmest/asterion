# 0063 - Choices as Text, and Names for the Outside

**Date:** 2026-12-22

**Changed later:** how all names of a type are written stands after each trait in `deriving`, and no longer after the name of the type (0098). A variant that holds something has its name in a field that the type names, a variant without fields has one form and not two, and what was `"values"` or a list of pairs is gone (0100).

## Context
Three of seven people who built programs with the language wrote an `Encode` and a `Decode` by hand to talk to somebody else's service. A status was `{"type":"Open"}` and not `"Open"`, and a field `userId`, `type`, or `$ref` could not be read by `deriving` at all. Options of a command and queries read such a type as text already, so the library did not agree with itself.

What others have, and how it fails people:

| | One name | All names of a type | What goes wrong |
|---|---|---|---|
| Go, tags | `` `json:"userId"` `` on each field | None | The tag is a text that nothing checks: a mistake in it is silent. JSON, SQL, and YAML each have one of their own |
| Rust, serde | `#[serde(rename = "userId")]` | `rename_all = "camelCase"` | Other libraries, for rows or options, have their own again. For a sum type it changes the variants and not their fields, which has another word |
| Swift, `Codable` | A list `CodingKeys` with all names, also those that are the same | A setting of the decoder, far from the type | One name that differs costs the whole list. Two places decide, and `homepageURL` does not survive the way there and back |

## Choice
- **A sum type whose variants all hold nothing is a text** in JSON, DynamoDB, and a log, and derives `FromColumn`, `ToPart`, and `FromField` as well. Reading takes the older form of a variant too, in both directions: when a type gets its first variant that holds something, its values become objects, and what was saved or sent before still has to be read. So the comparison of two versions of an API needs no rule about the form.
- **`as` and a text, after the name that it is another name for**: `user_id as "userId": u32`. `as` already gives another name in an import.
- **The same form after the name of a type** says how all names in it are written. The text is one of five that are examples of themselves, such as `"camelCase"`. A type has no name outside, so the place cannot mean anything else, and every other text is an error that lists the five.
- **One name for everything that is outside**: JSON, rows, CSV, options, settings, and DynamoDB. Variables and options are made of the words of the name.
- **Everything is checked**: a name that two fields have, and one that nothing uses because the type derives nothing for it, are errors.

## What we did not choose
- **`deriving (Codec(names: camel))`**: it is written again for each trait, and for one field it needs a second form.
- **A name for each kind of outside**: a type with three names for a field is hard to read. Two types and a function between them say what happens.
- **Settings of the reader**, as in Swift: the same type would be read in two ways, and the type does not say so.
- **More styles**: `lowercase` and `SCREAMING-KEBAB-CASE` can be written with a name for each variant.

## What it costs
- The JSON of a type changes when one of its variants gets a value. An older program cannot read the new variant anyway.
- A record that is a row in `snake_case` and JSON in `camelCase` is two types.

## Reconsider if
- Programs often need the two types above only for the names.
- Services have the name of the variant in another field than `type`.
