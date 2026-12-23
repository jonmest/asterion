# 0025 — A Language Server

**Date:** 2026-12-19

## Context
Code is written in an editor, and the editor showed nothing but colors: no errors while typing, no types, no way from a name to its declaration. Every editor in use speaks the Language Server Protocol, which is JSON-RPC 2.0 with a `Content-Length` header over the standard input and output of a process that the editor starts. One server therefore serves VS Code, Neovim, Helix, and the others.

The compiler already has what such a server needs: the messages with their places (`asterion-diag`), the formatter (`asterion-fmt`), what each name refers to (`asterion-resolve`), and the type of each expression (`asterion-check`). A compilation of a real example takes well under a second once the standard library is prepared (`Library`, `asterion dev` uses it in the same way).

## Choice
`asterion lsp` starts the server (`[PKG-24]`). Its logic is a crate of its own, `asterion-lsp`:

1. **It reads no file and starts nothing.** It gets the standard input and output as streams, and a `Host` that reads the packages of a file from the disk. `asterion-cli` gives it both, as it gives the compile crate its sources (`[STD-12]`). Tests give it packages in memory.
2. **One thread, and an analysis when nothing else is waiting.** A change only marks its package. After each message, the server looks whether the next one has already arrived, in what it has read but not used yet; if so, it takes that first. Several changes in a row are analyzed once, for the latest text, without a second thread. Before an analysis, `asterion lsp` also waits five milliseconds for another message, because an editor asks for completion right after a letter: that is answered from the analysis before, in a few milliseconds instead of a tenth of a second. Other requests about a document are answered after the changes before it are analyzed. The packages that use a changed one are analyzed after it, one at a time, and only while no message is waiting.
3. **Whole packages, every time.** A change compiles the package of the file again, with the prepared standard library, the texts in the editor instead of those on the disk, and the test files. So the messages are those of `asterion test`, also in files that are not open. Nothing is kept from one analysis to the next except the result.
4. **The compiler says what is where.** `asterion_compile::analyze` compiles as `compile_packages` does, and also makes an `Index`: for each place, the type as messages write it, the variable or declaration that a name refers to, its header and doc comment, and the outline of each file. The server only looks things up in it and converts places.
5. **The protocol is written by hand.** The framing, a few types for the requests and notifications that are supported, and the answers. Only one file reads JSON from the editor. `serde_json`, which the workspace already has, reads and writes the JSON.
6. **The capabilities say only what works:** full text with each change, diagnostics, hover, definition, the outline of a document, and formatting. Positions count bytes of UTF-8 when the editor offers it, as the compiler does, and code units of UTF-16 otherwise.
7. **A difference of two types is two lines in the message.** Editors show the message in a font whose letters can have different widths, so the marks under the parts that differ would stand in the wrong places. The message has `expected:` and `actual:` under each other, and the notes after them; the labels are related places.

## What we did not choose
- **A library for the protocol (`tower-lsp`, `lsp-server`, `lsp-types`).** They save the framing and the types, which are a few hundred lines, and bring an async runtime or many types that the server does not use. What the server does is small and has to be exactly right; it is easier to keep right where all of it can be read.
- **An async runtime, or a thread that analyzes in the background.** It would answer a hover while a package is analyzed. An analysis of a real package takes a tenth of a second, and a second thread needs shared state, which the compiler avoids (`[STD-14]`).
- **Analysing only the changed file, or keeping results between changes.** Faster for large programs, but it needs a compiler that knows which results depend on which file (`design/later/backends.md`, `[ARC-01]`). Until programs are that large, compiling the package again gives results that are always the same as those of the command line.
- **Jumping into the standard library** at first. It came later, see below.
- **Completion** at first. It came later, see below.

## Later: completion, signature help, and the standard library on the disk
- **Completion uses the analyses that there are.** An analysis keeps what the program declares (its parsed files, module scopes, signatures, and modules), and the `Index` keeps the type of each piece of code as far as completion needs it: the declaration or built-in type whose module has its functions. `Compilation::members`, `names`, and `variants` turn them into candidates when they are asked, so an analysis does not make a list for every place. The server reads the text in the editor to find out what is asked, and does not analyze the latest change first: a place whose line is the same up to it in an older text is the same place there. So the answer after a `.` takes about a millisecond once an analysis is there.
- **Code before an unfinished `.`.** The parser keeps `model.title` before a `.` without a name, but nothing checks it, since the expression around it is an error. The server then asks the analysis before the latest one, in which the code was often still complete, then analyzes the latest change, and at last the text without the dot and the name after it, an analysis that is not kept and whose diagnostics are not shown. We did not change the parser or the checker to type such code, because what they report for incomplete code would then change too.
- **Signature help** finds the function of the call around the place among the same candidates, and the parameters in its header.
- **The library on the disk.** `asterion-cli` writes the sources that it brings into `<cache>/<version>-<hash>/stdlib` when the server starts, read-only, and the server leads there. The hash of all sources is in the name, so a program built from other sources never shows a file that is not the one it compiled. At first, a file of that folder that was open in the editor was not analyzed. It is now, see below.
- **Changes in a row are analyzed once, but no analysis is stopped.** A change is analyzed only when no other message is waiting, so a burst of changes is analyzed once. An analysis that has started cannot be stopped when the next change comes: that needs a second thread or a look into the pipe without waiting, which only some systems have. On `examples/notes_web` an analysis takes about 70 to 150 ms with an error and 150 to 350 ms without one, on a busy machine.

## Later: the standard library itself in the editor
- **Why.** A jump to a declaration often ends in the library. Its files had no answers in the folder of the same version, and wrong errors everywhere else: in our repository, and in the folder of an older version that an editor still had open after an update.
- **How a file of it is recognized.** By files that every version has and no program has together, next to each other: `prelude.ast`, `array.ast`, `i32.ast`, and `string.ast`. The path alone would not do, as the repository can be anywhere, and `prelude.ast` alone would not either, as a program can have a module with that name. A folder that is a package or its `src` is never the library, whatever its modules are called.
- **What is analyzed.** `Library::of` runs the steps on the files that are there, and `Library::analyze` makes an analysis of the library itself. If the declarations are those of the library inside the program, which is so in the copy for the editor, that one is used and nothing runs twice.
- **What runs again after a change.** The steps on all of the library take half a second, or two on a busy machine. The inside of a function never matters to others (`[PAT-02]`), so only the changed files are compiled, with what is known about the others. That takes 60 to 160 ms on the same busy machine. If a declaration changed, the errors of the changed file come first in the same way, and the whole library is checked once the editor has sent nothing for half a second. While a file cannot be parsed, the others keep what they had.
- **No hints about code that can stop the program.** The library has such code on purpose and says so to its callers.

## Later: old copies of the standard library
- Each build of the compiler with another library writes a copy of about a megabyte. A time alone does not say that a copy is used, since a server can run for weeks. A lock alone does not either, since an editor starts and ends its server. So there are both. A day is enough, because a copy that is missing is written again in a moment.
- **Not chosen: one folder for all versions.** A server would then lead to a file that is not the one that it compiled.

## Costs
- A large program is compiled whole after each change. With the standard library prepared, `examples/notes_web` with its dependencies takes about 50 ms with an error and about 110 ms without one in a release build on a busy machine; a program ten times as large would make typing feel slow.
- The index holds a text for the type of every expression, which costs about a fifth of an analysis.
- Each editor needs a few lines to start the server; VS Code needs an extension with a client.

## Reconsider if
- Analysing a package after a change takes longer than about 300 ms for programs that people write.
- Renaming or finding all uses are wanted: they need the index to know the uses of each declaration.
- Completion is often empty after a `.`, because neither analysis knows the code before it: then the checker should type the code before an unfinished `.`.
- The protocol needs many more types, so that writing them by hand costs more than a library would.
