# `asterion-rename`

Writes programs anew after names of the standard library changed: their imports, calls, types, and
patterns, in packages, in single files, in the code of documents and comments, and in the texts of
tests. Only developers of Asterion use it, with `cargo run -p xtask --features rename -- rename`.

It knows what a name stands for from the compiler, and never from the text: each program is compiled
with the library that it was written for, and `Compilation::uses_in` gives the declaration behind
each name, as the editor needs it for a new name (decision 0074).

## How it works

1. **Table.** `table.rs` reads the old and the new names. `->` is a change that needs nobody, `!>` one
   that a person looks at, and `-` a name that is gone.
2. **Sources.** `sources/` finds the programs: packages with what they depend on, files that stand
   alone, and pieces of other files (`places.rs`), each letter with its place in the file.
3. **Names.** `declared.rs` says what a declaration of the old library is, and `rewrite/names.rs` what
   the code becomes with the words before it. `new_library.rs` knows whether a function of the new
   library is written with its type, as `Date.parse(text)`, or with its module.
4. **Imports.** `rewrite/imports.rs` writes the imports that the new names need.
5. **Result.** `repository.rs` puts the changes together. A place for a person gets a line
   `// RENAME: why` above it in a file with code, and all of them are listed.
