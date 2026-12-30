# 0098 — Names Belong to Each Trait

**Date:** 2026-12-30

**Status:** Decided. It is in `[TYP-67]`, `[TYP-39]`, and `[TYP-101]`.

## Context
Record 0063 gave all names of a type one way to be written outside, after the name of the type: `type User as "camelCase" = { ... }`. Two things were wrong with it:

- **`as` had two meanings.** After a field, a variant, and an import, it gives another name for the thing before it. After a type it gave no name: `"camelCase"` is a way to write other names, and a type has no name outside.
- **A row and JSON often differ.** A table has `user_id` and a page expects `userId`. That was two types with the same fields and a function between them, only for the names.

`Codec` was a word that only the compiler knew. It stood after `deriving`, but `T: Codec` was an error, so the library wrote `T: Encode + Decode` everywhere.

## Choice
- **`names` stands after the trait that writes them**: `deriving (FromRow, Codec(names: "camelCase"))`. It is written as an argument with a name is in a call. Whoever reads the clause sees what is written how.
- **`as` only ever gives another name.** It stays at fields and variants, and is the same for every trait, because it says what the thing is called and not how names are written.
- **Two traits that belong together have the same `names`**, such as `Encode` and `Decode`. A type that cannot read what it wrote is a mistake in every program that we could think of.
- **`trait Codec = Encode + Decode` is a declaration that everybody can write.** `effect App = Db, Log` does the same for effects. The compiler knows nothing about `Codec` any more.
- **What a name for several traits stands for are whole traits.** An associated type is fixed at the bound, and one trait alone gets no second name. No program needed either.

## What is given up
- A type for JSON and a database with the same way of writing in both says it twice, and `ToSql` and `FromColumn` say it once each. A program can give these two a name of their own; the library waits until many need it.
- 0063 refused this form because a single field would need a second one. It has one, and it is `as`.
- One type can now have two names for a field, which 0063 wanted to avoid. Both can be read at its declaration.

## Reconsider if
- Types often derive four or more traits with the same `names`.
