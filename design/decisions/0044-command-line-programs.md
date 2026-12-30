# 0044 — What Command Line Programs Get

**Date:** 2026-12-22

**Changed later:** `short`, `default`, and the others take a field by its name, `.loud`, which the compiler checks ([0102](0102-fields-by-their-names.md)).

**Changed by [0069](0069-files.md):** there is no `FileSystem` any more, a program can walk with `for`, find files by a pattern, and a copy has the permissions of the file.

## Context
Every program with options took `Env.args()` apart by hand, without `--help` and without the nearest name for a mistyped option. A program could not walk a folder without the danger of a circle of links, make a temporary folder that nobody else can open, or carry a file inside itself.

## Choice
- **Options are a record with `deriving (Arguments)`** (`[PRG-52]`). The type of a field says how it is read, and its documentation comment is its help, so neither can be out of date. This is the first `deriving` that uses comments. They do not change what a program computes, only the text of its help.
- **Letters, defaults, variables, and positional arguments are values in code**, `args.program("greet").short("loud", 'l')`. A syntax for them after a field would be a new part of the language for one module. They name fields as text, which the compiler cannot check. So a wrong name panics in every call of `parse`, and any test finds it.
- **`parse` is a pure function**, and `run` is the only one with effects.
- **The trait has one function, `reader`**, which gives a `Reader` with the description and the function that reads. A type that is written by hand needs one line: `args.value(parse)`.
- **`FileSystem` is an effect of its own** (`[PRG-53]`), for the reason that `StandardError` is one (decision 0039): more operations in `Files` would break every handler of it. *This counts less now: `files.in_memory` handles both for tests, so few programs write a handler of their own.*
- **`keep` and `move` write to the disk first** on the native target. Without it, `save_text` could leave an empty file when the machine loses its power. It waits for the disk: a few milliseconds, or seconds on a disk that is busy with something else.
- **Packed files are named in the code** and not in `asterion.toml` (`[PRG-54]`), so that a name is written once. They are in `src`, as files of foreign code are, which `asterion dev` watches already.

- **Replacing a file is the mode `Replace` and the operation `keep`** (`[PRG-13]`). Before, the library wrote a second file and renamed it, with operations that know nothing of permissions and links: a saved script could not be run any more, a link became a file, and two tasks that saved to one path wrote the same new file. A single operation with all bytes would be simpler, but a download or a copy is too large for it, and three places wrote the rename by hand for this reason.
- **`move` took the place of `rename`.** Two operations that differ only on another disk would be a trap: the shorter one works until somebody has a second disk. It copies then, which is slow, but the new path appears in one step there too.
- **A new file has the usual permissions, and `private: true` makes it private** (`[PRG-13]`). Before, only its user could read any new file, so a page that a program wrote could not be served by another one, and nothing said why. For `Files.open`, private is a mode around another mode, `Private(Append)`. One more parameter of the operation would be one more in every handler and in every call, because an operation has no default values (`[EXP-08]`), and one more operation would be one more clause in every handler. A copy of a file that not everybody can read is private, which needs `FileSystem` for `copy`.

## Costs
- No package is new. The start program has four small functions more.
- An `Array[u8]` takes eight bytes for each byte on the native target, so a large packed file is cheaper as text.

## What we did not choose
- **Whole folders of packed files.** A program that serves a page has `asterion build` for it (`[PKG-22]`).
- **Reading options from a configuration file, and completion for shells.** Nothing needs them yet.
- **Patterns such as `**/*.md`.** `walk` with `filter` and `path.extension` does it.
- **Options that exclude each other.** A sum type with commands says most of it, and the program can check the rest.
