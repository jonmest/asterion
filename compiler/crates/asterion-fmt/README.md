# `asterion-fmt`

`asterion-fmt` formats Asterion source code in the one official style (ARC-24).

There are no style options. Formatting valid code keeps its meaning, loses no comments, and gives
the same result when run twice. Code with syntax errors is refused with `FormatError::Syntax`.

## How it works

The formatter parses the whole file with `asterion-syntax`, turns the syntax tree into a layout
description, prints that description at a width of 100 columns, and then parses its own output to
check that nothing was lost.

- **Layout description (`doc.rs`).** A `Doc` describes text with places where it may break:
  line and soft line breaks, indentation, groups that stay on one line if they fit and are not
  longer than they may be, values that move to the next line when that keeps them together, calls
  that stand under a closing bracket, comments at line ends, and hugs such as `f(a, fn() {`. The
  printer in `print.rs` chooses which optional breaks become newlines.
- **Lists (`lists.rs`).** Brackets have styles: commas, values, array items, record fields,
  statements, and match arms. `SHORT` is how long several elements on one line may be. When broken,
  each item gets its own line and the brackets have their usual spacing.
- **Rules (`rules/`).** One place each for declarations and files, imports, effects, arguments,
  record updates, chains, and all other nodes. Code stays as written in three ways: single blank
  lines, a line break right after the opening bracket of a block, record, array, or `match`, and
  line breaks before `|>`, `.call()`, and `| Variant`.
- **Comments (`comments.rs`).** Comments between list items and chain steps stay attached where
  they were written. In a place where moving a comment could change what it refers to, the node
  is left as written.
- **Safety check (`format.rs`).** The result is parsed again and compared with the original
  syntax tree after ignoring layout separators and the needless `= { ... }` form. If they differ,
  formatting returns `FormatError::WouldChangeCode` instead of losing code.

## Heads-up when changing it

- **Whitespace-only changes must preserve the syntax tree.** The reparse check is the last line
  of defense; the rules themselves should make that check unnecessary.
- **Comments are not optional.** Before moving or removing trivia, check how `comments.rs`
  classifies it. A comment in an unusual place is a reason to leave the node alone, not to drop
  the comment.
- **Formatting must be idempotent.** Running the formatter on its output must change nothing.
- **Keep the width and style single.** Do not add configuration for width or style; ARC-24 and
  the language design allow one style.
- **Input must be valid.** Syntax errors are reported to the caller by `FormatError::Syntax`.
  The command line decides how to show them.

## Tests

`tests/it/style.rs` checks specific style rules with snapshots and examples, including long
signatures, effect rows, imports, updates, and variants. `tests/it/lines.rs` checks what goes on
several lines.
`tests/it/properties.rs` generates code with awkward gaps and comments and checks both stability and
idempotence. Another test checks that long and deeply nested code does not crash.

From `compiler/`:

```text
cargo nextest run -p asterion-fmt --locked
```
