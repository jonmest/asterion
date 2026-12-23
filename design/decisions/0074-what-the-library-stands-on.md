# 0074 — What the New Library Stands On

**Date:** 2026-12-23

**Status:** decided. The owner accepted a new design of the standard library: folders by subject, one place for each function, and nothing written twice. This is what the compiler needs for it.

## One table of what the compiler knows of the library
84 files of the compiler named a module of the library, such as `"std/http"`. Moving one meant finding all of them, and a forgotten one was no error: a loop was only slower, or a warning did not come.

- `asterion-spec` has the table (`[WS-16]`), because every crate that needs it can use that one already, and because it has the other data that the compiler shares. `asterion-lsp`, `asterion-mir-lower`, `asterion-proto`, and `xtask` may use it now as well. It has no behavior: paths, names, and lists of them.
- A path is a constant and not a text, so a mistyped one does not compile. A test looks for each module and name in the library, also behind an index, so one that moved is an error.
- Code that `deriving` writes finds declarations only through the table.
- The targets do not look for names or files. Core has the declarations that they treat in a special way (`Program::known`), and the step that makes Core finds them with the table.

A few names are still outside of the table: those of the operations that the runtime library does, in `asterion-mir-lower` and in `runtime.js`. A test compares the first list with the library, and every program for a page needs the second.
