# 0025 — A Language Server

**Date:** 2026-12-19

## Context
Code is written in an editor, and the editor showed nothing but colors: no errors while typing, no types, no way from a name to its declaration. Every editor in use speaks the Language Server Protocol, which is JSON-RPC 2.0 with a `Content-Length` header over the standard input and output of a process that the editor starts. One server therefore serves VS Code, Neovim, Helix, and the others.

The compiler already has what such a server needs: the messages with their places (`asterion-diag`), the formatter (`asterion-fmt`), what each name refers to (`asterion-resolve`), and the type of each expression (`asterion-check`). A compilation of a real example takes well under a second once the standard library is prepared (`Library`, `asterion dev` uses it in the same way).

## Choice
`asterion lsp` starts the server (`[PKG-24]`). Its logic is a crate of its own, `asterion-lsp`:

1. **It reads no file and starts nothing.** It gets the standard input and output as streams, and a `Host` that reads the packages of a file from the disk. `asterion-cli` gives it both, as it gives the compile crate its sources (`[STD-12]`). Tests give it packages in memory.
2. **One thread, and an analysis when nothing else is waiting.** A change only marks its package. After each message, the server looks whether the next one has already arrived, in what it has read but not used yet; if so, it takes that first. Several changes in a row are analyzed once, for the latest text, without a second thread and without a way to peek at a pipe that only some systems have. A request about a document is answered after the changes before it are analyzed.
3. **Whole packages, every time.** A change compiles the package of the file again, with the prepared standard library, the texts in the editor instead of those on the disk, and the test files. So the messages are those of `asterion test`, also in files that are not open. Nothing is kept from one analysis to the next except the result.
4. **The compiler says what is where.** `asterion_compile::analyze` compiles as `compile_packages` does, and also makes an `Index`: for each place, the type as messages write it, the variable or declaration that a name refers to, its header and doc comment, and the outline of each file. The server only looks things up in it and converts places.
5. **The protocol is written by hand.** The framing, a few types for the requests and notifications that are supported, and the answers. Only one file reads JSON from the editor. `serde_json`, which the workspace already has, reads and writes the JSON.
6. **The capabilities say only what works:** full text with each change, diagnostics, hover, definition, the outline of a document, and formatting. Positions count bytes of UTF-8 when the editor offers it, as the compiler does, and code units of UTF-16 otherwise.
7. **A difference of two types is two lines in the message.** Editors show the message in a font whose letters can have different widths, so the marks under the parts that differ would stand in the wrong places. The message has `expected:` and `actual:` under each other, and the notes after them; the labels are related places.

## What we did not choose
- **A library for the protocol (`tower-lsp`, `lsp-server`, `lsp-types`).** They save the framing and the types, which are a few hundred lines, and bring an async runtime or many types that the server does not use. What the server does is small and has to be exactly right; it is easier to keep right where all of it can be read.
- **An async runtime, or a thread that analyzes in the background.** It would answer a hover while a package is analyzed. An analysis of a real package takes a tenth of a second, and a second thread needs shared state, which the compiler avoids (`[STD-14]`).
- **Analysing only the changed file, or keeping results between changes.** Faster for large programs, but it needs a compiler that knows which results depend on which file (`design/later/backends.md`, `[ARC-01]`). Until programs are that large, compiling the package again gives results that are always the same as those of the command line.
- **Jumping into the standard library.** Its files are inside the compiler and not on the disk. Writing them into a folder of the cache would make it possible; hover already shows the header and doc comment of its declarations.
- **Completion now.** It needs the type of the code before a `.` while the code is not finished, and a list of what can be called on a type, which the checker only looks up by name so far. Half a completion is worse than none.

## Costs
- A large program is compiled whole after each change. With the standard library prepared, `examples/notes_web` with its dependencies takes about 50 ms with an error and about 110 ms without one in a release build on a busy machine; a program ten times as large would make typing feel slow.
- The index holds a text for the type of every expression, which costs about a fifth of an analysis.
- Each editor needs a few lines to start the server; VS Code needs an extension with a client.

## Reconsider if
- Analysing a package after a change takes longer than about 300 ms for programs that people write.
- Completion, renaming, or finding all uses are wanted: they need the index to know the uses of each declaration, and completion needs the parser to keep the code before an unfinished `.`.
- The protocol needs many more types, so that writing them by hand costs more than a library would.
