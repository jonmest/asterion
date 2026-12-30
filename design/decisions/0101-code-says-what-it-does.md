# 0101 — Code Says What It Does

**Date:** 2026-12-30

**Status:** Decided. It is in `[EXP-08]`, `[EXP-29]`, `[PRG-70]`, and `[PRG-222]`. It takes the place of `[EXP-66]` and of what record 0073 says of the first argument.

## Context
Four things happened that nothing in the code said:

- A function called `embed` in the module of a type was called for every value in a text with a tag. Whoever wrote a function with that name for another reason changed what `sql"${id}"` does, and whoever read `sql` could not see what may stand in a `${}`.
- The first argument could be given without its name although it had a default value, and every other one could not. A reader had to count the parameters without a default value to know where `in_memory(a, b)` puts `a`.
- SQLite got another statement than the one in the program: `strict` was added to `create table`.
- A comment, `-- no transaction`, decided whether a migration is a transaction.

## Choice
- **A parameter names the trait that makes its values:** `fn sql(text: Array[String], values: Array[SqlPart] from ToSql) -> Query`. The signature is where people look for what a function takes. The trait has one function that every type has to write, and that one is called; its name does not matter. We looked at three other ways:
  - A trait of the library for the type of the parts, as `impl Embed for SqlPart`. It would have to say "for every type with `ToSql`", which a trait cannot say about another trait.
  - The trait as the type, `values: Array[ToSql]`. A trait is no type here, and the body gets `SqlPart`, so the signature would say something false.
  - A type parameter, `values: Array[T]`. Then all values of a text would have one type.
- **A parameter with a default value is always given by its name.** It is one rule without an exception, and `files.in_memory(contents: [..])` and `http.empty(status: 201)` say more than they did. The value before a dot still goes to the first parameter: there the place is what says it.
- **SQL goes to the database as it is written.** A `create table` for SQLite that is not `strict` is refused, and the message has the end to write. Taking it as it is would be less work for whoever brings tables from elsewhere. But a column `count integer` that takes `'many'` fails long after, where it is read, and this language finds such things early. SQLite has a word for it, so the program can say it.
- **A field of a migration says how it runs:** `runs: InTransaction` or `runs: OneByOne`. Each migration has it, because it decides what is left when one fails. For files, `Migration.from_files(files, one_by_one: ["12-index"])` has a list in the code, and a name that no file has is a mistake. A part of the name of the file, as `12-index.alone.sql`, would be read by nobody who does not know it.

## What is given up
- The migration for sessions is two functions, `sessions.postgres_migration()` and `sessions.sqlite_migration()`, because Postgres does not know `strict`. Statements for both databases were possible only for the few types that both have.
- `from` is one more word with a meaning at one place, in the few functions that are tags with values of several types.
- `lock.new(3)` and `retry(5)` are longer by a name.

## Reconsider if
- Programs need `from` for a parameter of a function that is no tag.
- Many bring files with tables for SQLite that are not strict, and change them without a gain.
