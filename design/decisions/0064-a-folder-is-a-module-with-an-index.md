# 0064 — A Folder Is a Module, and Its Index Passes On Names

**Date:** 2026-12-23

**Status:** decided. The owner asked for `pub import` and `lib.ast`. This is how they work together, and why.

## Context
A module is one file. `std/yaml` had 1,971 lines, because its parser and its writer belong together for those who use them. Split into files, each user would have had to know which file has what, and moving a function would have broken them.

## Decided
- **`yaml/lib.ast` is the module `yaml`** (`[MOD-01]`). Packages begin with `src/lib.ast`, so this is one rule for all folders. `yaml.ast` next to it is an error, because nobody could say which of the two an import means.
- **`pub import yaml/parser (parse)` passes on a name** (`[MOD-33]`). It is the import that everybody knows, with the word that everybody knows.
- **The word before a declaration says who can import it from its own file, and the word before an import who can import it from the index.** So the parts of a folder have `pub(pkg)`, and the index makes `pub` of it. The parts are then closed to other packages without another rule: a module without anything for them cannot be imported, and is not in the documentation.
- **One place for each name** (`[MOD-34]`). What is `pub` in its own file cannot be passed on, and only one index can pass on a name of a module. So "the public name" is never a choice: it is where the way of a declaration ends. Messages, the editor, the documentation, and `asterion publish` ask the same question and get the same answer.
- **`value.f()` looks in the module of the type, and then in its index** (`[EXP-39]`). To another package, `value.f()` and `yaml.f(value)` are the same functions. The module of the type comes first, so what a file says about its own type does not change because of an index. (Since [0104](0104-where-a-dot-looks.md), the two cannot both have a function for the type under one name.)
- **Two types with functions of the same name** keep them `pub` in the module of each type, and the index passes on only the types. `Day.parse` and `Time.parse` can then both exist, which one list of names cannot hold.
- **An import with `pub` gives the module no name.** Files are often called like the one function in them, as `area.ast` with `area`. With the name of the module, `pub import shapes/area (area)` would have been an error in the most natural index.
- **The order of an index stays**, in the formatter and in the documentation, and a comment above an import is the heading of a group. An index is read as a table of contents, and only its writer knows what comes first.
- **A circle is reported where a part imports its index**, with the modules to import instead, because the index needs its own imports.

## What we did not choose
- **A whole module, as in `pub import net/route`.** `import net/route` works already if the module has something for others, and `http.route.get` would have been a second way to write it.
- **Another name for what is passed on.** No case in the library needs one, and it would give a declaration two names.
- **Leaving out `with` to pass on everything.** A new helper in a part would be public by accident, and a reader of the index would not see what it has.
- **Modules that are private by their place**, such as everything below a `lib.ast`. `std/http/route` is below `std/http` and for everyone. The word on the declarations says it already.
- **`pub` in the parts as well.** Then `yaml.parse` and `yaml/parser.parse` would both be public, and messages, documentation, and versions would have to choose.
- **Passing on what is from another package.** Whoever gets a type of a dependency can depend on it. No program needs more so far. It would also put the versions of two packages into one name.
- **Functions of the type in all files of the folder, also if the index does not pass them on.** It would be found by whoever has the source open, and nobody else could say why it works.

## What it costs
- Every name that others use stands twice: in its file and in the index. A name that is forgotten there is found by the first test that uses it from outside, and a type that is forgotten by the compiler (`[MOD-12]`).
- The compiler prepares a folder of the library as a whole if a program imports its index or one of its parts, as it did with the one file. The time follows the lines: a program without imports reads 9,400 lines of the library, and each 10,000 more double its time. `std/yaml` as 12 files takes the same time as it took as one. An index in front of unrelated modules would therefore make small programs slower, so those stay modules of their own.
- A call `value.f()` looks in one module more for each index above the type.
