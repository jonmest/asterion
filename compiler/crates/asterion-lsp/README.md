# `asterion-lsp`

`asterion-lsp` is the Asterion language server. It speaks the Language Server Protocol to an
editor and answers with diagnostics, hover types, definitions, references, highlights in a file,
outlines, completion, signature help, rename, inlay hints, folding ranges, workspace symbols,
semantic tokens, formatted text, and quick fixes for errors and for operations that can stop the program.

The crate never reads the disk itself. A `Host` trait gives it packages and source files, so the
same server runs against the real filesystem in `asterion-cli lsp` and against an in-memory
package in tests (STD-12).

## How it works

The public entry point is `serve(input, output, host, library)`. It runs one loop over framed
messages on the given streams.

1. **Wire and protocol.** `wire.rs` reads and writes `Content-Length` framed messages.
   `decode.rs` is the only module that parses untrusted JSON into typed requests and
   notifications; malformed messages get protocol errors instead of crashing. `reply.rs` writes
   JSON-RPC responses, notifications, and error codes.
2. **Server state.** `server.rs` tracks the protocol phase (`initialize`, running, shutdown),
   negotiates position encoding, and dispatches requests. `text.rs` converts between the editor's
   line and UTF-16/UTF-8 columns and the compiler's byte offsets.
3. **Workspace and analysis.** `workspace/documents.rs` keeps open document text (which replaces the disk
   copy), groups files by package root, and caches the latest and previous `Compilation` for each
   package. A change only marks its package. Analysis runs when no other message is already
   waiting, or before a request needs it, so several edits become one analysis. The server calls
   `asterion_compile::analyze` and publishes diagnostics per file, clearing old ones when a file
   is fixed or closed. `workspace/dependents.rs` keeps the packages that use a changed one. They are
   checked after it, one at a time and only while the editor has sent nothing else.
   `workspace/library.rs` is for files of the standard library itself (`Role::Library`, and
   `Role::LibraryCopy` for one that is only read, whose problems are not shown). Only changed files are
   compiled after each change, and all of them once the editor is quiet after a declaration changed.
   Such an analysis can have a library of its own, so ask `Analyzed::library`, not the one of the server.
4. **Answers.** `answers.rs` uses the analysis `Index` and `Compilation` for hover (type, name,
   declaration header, doc comment), definition (including files of the standard library that
   the host wrote to disk), outline, and formatting through `asterion-fmt`. `typing/` handles
   completion after a dot, variants in patterns, fields of record literals, modules and names in
   imports, names and keywords in scope, and names that need an import, which come with the change
   of the imports, plus signature help for the innermost open call. `hints/` walks the checked code of each file without errors
   and adds quiet hints, with severity Hint and code `can-panic`, where an operation can stop the
   program, such as a division by a variable, an index, or a call of `expect`. These hints are
   sent after the ordinary diagnostics of the file and never appear in the compiler's own output.
   When the cursor is on a `can-panic` hint, `textDocument/codeAction` offers one quick fix of
   kind `quickfix` for each hint whose edit can be made safely from the text: a division or
   remainder becomes a call of `try_div` or `try_rem`, reading `items[i]` becomes
   `items.get(i)`, and a call of a library function gets the name of its safe partner. There is
   no quick fix for `expect`, whose safe partners take other arguments, or for an index that an
   assignment changes. The safe function gives `Option[...]`, so the code around the changed
   expression will not check until the user deals with the `None`. This is intended: the next
   compiler message says what to do with the `Option`.
   Where the compiler warns that a value from outside reaches the operation (`[TYP-65]`), the
   hint is left out, because the warning says more, and its quick fix is offered anywhere on the
   warning instead.
   `requests/` answers the other requests, and `renaming/uses.rs` finds every use of a declaration in all packages
   of the workspace, for `textDocument/references` and for renaming, `textDocument/documentHighlight`
   marks the uses in one file,
   `textDocument/inlayHint` shows inferred types and effects that were not written, and what each `with` handles,
   `textDocument/foldingRange` folds blocks, matches, declarations, comments, and imports,
   `workspace/symbol` finds names by a part of them, `textDocument/semanticTokens/full`
   gives the kind of each word, and `textDocument/rename` with `textDocument/prepareRename`
   changes a name in every file that uses it. `renaming/checked.rs` compiles the result before the
   editor gets it, and refuses it if a name would stand for something else or there is a new error.
   `renaming/moving.rs` changes the imports of a file that gets another path.
5. **Typing in incomplete code.** Completion and signature help read the text around the cursor
   to see what is asked. If the latest analysis could not check the code before the cursor, they
   fall back to the previous analysis; offset positions are unchanged for text that did not
   change, so no wait for a new analysis is needed.

`requests/debugging.rs` is not a part of the server: it answers an editor that wants to debug a
program with a mistake, in the Debug Adapter Protocol, whose messages have the same frame (PRG-76).
When there is a program, the debugger answers.

## Requests

The server announces these capabilities in its answer to `initialize`:

| Request | What it answers |
|---|---|
| `textDocument/hover` | The type and declaration at a place, with its doc comment |
| `textDocument/definition` | Where the name at a place is declared |
| `textDocument/implementation` | The clauses that handle an operation, or the implementations of a trait or its function |
| `textDocument/references` | Every use of the name at a place in all packages of the workspace, with or without the declaration |
| `textDocument/documentHighlight` | The uses of the name at a place in its own file |
| `textDocument/prepareRename` | The range and text of the name at a place, when it can be renamed |
| `textDocument/rename` | Every edit that changes the name at a place, across all packages of the workspace, with the file of a module |
| `workspace/willRenameFiles` | The edits of the imports for files and folders that the editor moves |
| `textDocument/completion` | Names and keywords that can be written at a place, fields in a record, modules and names in an import, traits after `deriving`, variants in a match, and operations of an effect |
| `textDocument/signatureHelp` | The signature of the call around a place, with the parameter at it marked |
| `textDocument/documentSymbol` | The declarations of a file as a tree |
| `textDocument/formatting` | The formatted text of a file, or none if it does not parse |
| `textDocument/codeAction` | Quick fixes for the errors, warnings, and hints that a range touches |
| `textDocument/inlayHint` | The type of a `let` and the effects of a function that were inferred but not written, and the effects that a `with` handles |
| `textDocument/foldingRange` | The lines of blocks, matches, type and effect declarations, comments, and import groups that can be folded |
| `workspace/symbol` | The names of every file of the workspace that contain a part of a name, public ones first |
| `textDocument/semanticTokens/full` | The kind of each word in a file: keyword, type, effect, function, parameter, variable, variant, field, string, number, comment, or operator |

Diagnostics are sent as `textDocument/publishDiagnostics` notifications.

## Main parts

| Path | What is in it |
|---|---|
| `src/server.rs` | The message loop, lifecycle, capabilities, dispatch |
| `src/workspace/documents.rs` | Open documents, and which diagnostics each file has |
| `src/workspace/analyses.rs` | What the compiler found out about packages, and finding a document in it |
| `src/workspace/library.rs` | The standard library when its files are open themselves |
| `src/answers.rs` | Hover, definition, outline, formatting, and code action answers |
| `src/workspace/dependents.rs` | The packages that use a changed one |
| `src/renaming/` | Every use of a name, rename with its check, and moved files |
| `src/requests/` | Lists of uses, highlights, inlay hints, folding ranges, workspace symbols, capabilities, and semantic tokens |
| `src/typing/` | Completion candidates and signature help |
| `src/hints/` | The fixes of messages and where their text goes, and hints for checked code that can panic with their fixes |
| `src/host.rs` | The `Host` trait for packages, real paths, standard-library files, and workspace packages |
| `src/diagnostics.rs` | Converting compiler diagnostics to editor diagnostics |
| `src/decode.rs`, `src/reply.rs`, `src/wire.rs` | JSON-RPC and LSP message encoding |
| `src/text.rs`, `src/uri.rs` | Positions, encodings, and file URIs |

## Heads-up when changing it

- **Keep the crate free of file and environment access.** Add capabilities through `Host`, not
  by opening files here. The command line implements the disk host and supplies the standard
  library.
- **Positions are not bytes.** The compiler works in UTF-8 byte offsets; the protocol defaults
  to UTF-16 code units and may negotiate UTF-8. Convert only at the boundary in `text.rs`.
- **Edits can be incomplete.** Users type code that does not parse yet. Completion, signature
  help, and hover should use the text and the available analyses rather than requiring a fresh,
  error-free compile.
- **Publish diagnostics as replacements.** A document's diagnostics belong to the latest
  analysis of its package; changing or closing another file can also fix or break it.
- **Keep the loop single-threaded and non-blocking.** Analyze only when the editor is idle or a
  request needs the answer. Do not wait on a background thread the protocol cannot interrupt.
- **Only `decode.rs` reads arbitrary JSON.** Keep the rest of the server typed.
- **Fixes of errors come from the message.** `hints/reported.rs` offers each hint and fix of a
  report that has edits. What to change is decided where the message is made, never here: an edit
  says "these arms are missing" or "this effect". `hints/layout.rs` and `hints/imports.rs` find out
  where that goes in the text. If the file has the form of `asterion fmt`, the result has it too.
- **Answer before analyzing.** `Host::has_input` waits a moment for a question about a change, such
  as completion after a letter. It is answered from the analysis before, and the change is analyzed
  after it.
- **Quick fixes use the hint data.** A quick fix reads the ranges that `hints/` kept when it
  found the hint, not the text again.

## Tests

The integration tests run sessions with the server using an in-memory `Host`. `documents.rs`
covers diagnostics, hover, definitions, and publication across edits; `hints.rs` covers the hints
for code that can panic and the quick fixes for them; `questions.rs` covers outline and
formatting; `requests.rs` covers references, highlights, inlay hints, folding ranges, workspace
symbols, and semantic tokens; `completion.rs` covers completion and signature help even in broken
code; `rename.rs` covers prepareRename and rename in one package, and `workspace/` everything across
packages, where each test applies the answer and compiles the result; `traits.rs` covers names for
several traits and what stands after `deriving`; `library.rs` covers files of the standard
library that are open themselves; `more.rs` covers completion in
imports and records and questions across packages and the standard library; `lifecycle.rs` covers
protocol phases, encodings, malformed messages, and unknown request errors.

From `compiler/`:

```text
cargo nextest run -p asterion-lsp --locked
```
