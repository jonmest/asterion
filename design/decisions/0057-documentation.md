# 0057 - Documentation of Packages

**Date:** 2026-12-22

## Context
The comments of the standard library were read by `cargo xtask codegen` alone, which wrote `docs/4-library.md`. A person who writes a program had to look there, and had nothing for the packages that the program uses. Of the 9 examples in the comments of the library, 4 did not compile when they were first checked: nothing had noticed that the functions had changed.

## Choice
- **A crate `asterion-doc`** makes the documentation from source text: `asterion doc` shows it in a terminal and as a website, and `cargo xtask codegen` writes `docs/4-library.md` and `docs/6-pages.md` with it. It uses only `asterion-syntax` and `asterion-spec`, so documentation works for a program with mistakes. The meaning of the type names in the code follows from the imports.
- **One command, `asterion doc`,** for the package, its dependencies, and the library. What is asked for is a name as code writes it, and a name that does not exist is a search. A separate command for searching would be a second way.
- **Examples are tests** (`[CMD-05]`), in the same form as the lines of `asterion run -`. An example is a file of its own and has its imports, although this makes it longer, because a reader copies it. What cannot run in a test is put into a function, so no mark for "do not run" is needed.
- **The website is made of plain files**, with one short script for the search, which is written by hand. Search works with `file://`, so the names are a script and not data to load.
- **Modules are documented with `///` only.** The library and the examples used `//!`, which the specification does not have.

## What we did not choose
- **A crate for Markdown.** Comments use paragraphs, lists, headings, code, bold words, and links, which take 150 lines. Everything else is shown as it is written.
- **Documentation from the checked program.** It would know every type, but a program with a mistake would have none, and the page of the library would take the compiler to make.

## Reconsider if
- Comments need more of Markdown, such as tables.
