# `asterion-diag`

`asterion-diag` defines what a diagnostic *is*: a rule, a place, a message, and optional extra
information. It collects diagnostics and produces the proof value that says an error was reported.
It never prints anything and never decides how a message looks.

Every compiler stage reports through this crate. `asterion-render` turns the data into terminal
text or JSON, and `asterion-lsp` turns it into editor diagnostics.

## What it provides

- **`Report`.** A diagnostic's content: an optional `SpecRule`, one main `Location`, a message,
  labels at other places, notes, hints with the edits that an editor can make, and an optional
  `Difference`. A `Fix` has edits as well, but only an editor shows it: it belongs to a message whose
  text says already what to do. An edit says what changes, such as "this arm is missing". Where its
  text goes, and how it is laid out, is decided where the text of the file is, in `asterion-lsp`.
  `once` marks a problem that one change solves in the whole file, so that it is shown once.
- **`Location`.** Either a text range, used by the lexer and parser, or a node anchor, used by
  later stages. Anchors are resolved to current positions only when the diagnostic is shown
  (PAT-12), so changes to earlier text do not invalidate them.
- **`Difference`.** Two things that should match, such as two types, with their equal and
  different parts described as data. It supports inline changed parts, parts that fit without
  being equal, parts that only one side has, and lists. `asterion-render` lays them out under
  each other.
- **`Diagnostics`.** An ordered collection with `error`, `warning`, and `internal_error`.
  Emitting an error returns an `ErrorReported`.
- **`ErrorReported`.** Proof that an earlier error was reported. It can only be created by
  `Diagnostics`. Code that produces a placeholder for broken input takes this proof, so a
  placeholder cannot exist without a message (PAT-06).
- **`ice!`.** Reports a broken assumption in the compiler itself, records where the compiler saw
  it, and returns `ErrorReported` instead of panicking (STD-03).

`Severity` is `Error`, `Warning`, or `InternalError`. Errors and internal errors stop a program
from being produced; warnings do not.

## Heads-up when changing it

- **This crate stores messages; it does not format them.** Presentation belongs to
  `asterion-render` and the language server.
- **Messages are prose for users.** Start with a lowercase letter, have no full stop at the end,
  and never come from `{:?}` (STD-20, STD-26).
- **Name the rule.** Use `Report::new` with a `SpecRule` wherever one exists; compiler bugs have
  no rule and go through `ice!`.
- **Poison values need proof.** When a check fails but compilation continues, pass the returned
  `ErrorReported` into the broken value rather than inventing one.
- **A difference is structured, not a string.** If a message compares two types, build a
  `Difference` so that both terminal output and editors can mark the differing parts.

## Tests

The crate has unit tests for diagnostics and their sink. From `compiler/`:

```text
cargo nextest run -p asterion-diag --locked
```
