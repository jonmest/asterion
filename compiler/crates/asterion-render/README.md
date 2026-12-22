# `asterion-render`

`asterion-render` is the only place that turns a diagnostic into something people or other
programs read: colored terminal output, plain text, or JSON.

It takes diagnostics made by `asterion-diag` and a `Sources` value that can turn a node anchor
into a current span. It does not compile anything and does not decide what is an error.

## How it works

- **Resolve places.** `Sources` holds the source files and a callback that finds the current
  span of an `Anchor`. `Location::Text` already has a span; `Location::Node` is looked up only
  when the diagnostic is shown (PAT-12).
- **Terminal output.** `to_terminal` writes the severity and rule, the message, the marked
  source lines with labels, any type difference, notes, hints, and a line pointing to
  `asterion explain <rule>`. `Color::Ansi` adds color; `Color::Plain` emits the same text
  without escape codes so pipes and files stay readable.
- **Text from strangers.** Code, paths, and names can hold characters that change a terminal.
  `visible.rs` has the list of them, and shows each as it is written in code. The command line
  uses the same function for everything else that it prints.
- **Differences.** `difference.rs` and `layout.rs` render a structured `Difference` as two
  aligned lines with `^`, `+`, and `-` marks when it fits, or as a line-by-line diff when it is
  long. In a long one, `...` stands for the inside of long parts that are the same on both sides.
  Color, blue for the expected side and orange for the actual one, reinforces the marks and never replaces them.
- **JSON output.** `to_json` produces one JSON value per diagnostic, with severity, rule,
  message, resolved byte spans and line/column positions, labels, notes, hints, fixes, and the
  structured difference.

The crate writes to a `Write` given by the caller. It never opens files or touches the terminal
itself; the command line supplies the streams and decides whether to use color.

## Heads-up when changing it

- **Keep color optional in meaning.** A reader who cannot see color, or a test with
  `Color::Plain`, must get the same information from the marks and words.
- **Resolve anchors late.** Show the span that `Sources::find_node` returns at display time.
  A missing span should leave the place out, not crash.
- **Output is part of the contract.** Terminal and JSON output are compared by snapshots and
  used by editors; change the shape deliberately and review the snapshots.
- **Do not put formatting logic in `asterion-diag`.** Add new presentation here so every
  consumer gets it.

## Tests

`tests/it/` snapshots terminal output, JSON output, and difference layouts. Tests also check
that colors change nothing but colors, that missing node spans are handled, and that labels and
hints appear where expected.

From `compiler/`:

```text
cargo nextest run -p asterion-render --locked
```
