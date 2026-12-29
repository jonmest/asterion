# `asterion-syntax`

`asterion-syntax` reads Asterion source text and produces a lossless syntax tree plus a list of
syntax errors.

It knows only the spelling and grammar of the language. It does not know what names mean or what
types are. Parsing one file depends on nothing but that file's text, and whenever it finishes, the
tree prints back to exactly the original text, including spaces and comments.

## How it works

1. **Lex.** `lexer/lex.rs` cuts text into tokens. Every byte belongs to some token: whitespace
   and comments are tokens too. Strings and expressions inside `${...}` switch the lexer into
   another mode, and malformed input still produces a token and an error. If the quote of a string
   is missing, the string ends before the brackets at the end of its line that close code from before
   it, or at a quote in a later line, and other errors on this line are left out (`parse.rs`).
   Words that are keywords only at certain places, such as `type`, are names here, and
   `parser/words.rs` decides what they are (GRM-06).
2. **Parse.** `grammar/` has one function per part of the grammar, such as expressions, types,
   patterns, and declarations. These functions do not build a tree directly. They write parser
   events (`parser/events.rs`, PAT-05). When something is missing, `parser/recover.rs` records an
   error and skips ahead so parsing can continue. `parser/braces.rs` looks at all tokens before that
   and finds each `{` without a `}` from the indentation. In such code, the parser sees the end of the
   file where the next declaration starts, so that everything in it ends there. `parser/mistakes.rs`
   knows what people write who come from another language, such as `elif` or `var`; it is reported
   and read as what was meant.
   `parser/foreign/bits.rs` does the same for operators such as `>>`, and `parser/written.rs` finds the code
   that a message shows in a better form.
3. **Build the tree.** `parser/build.rs` turns the events into a `rowan` tree, puts comments and
   whitespace back in their places, and enforces the nesting limit (ARC-20).
4. **Walk it.** `tree.rs` exposes nodes and tokens. `ast/` wraps them in typed names such as
   `Fn`, `Expr`, and `Pattern`. Because code may be incomplete, every accessor can return nothing.

The entry points are `parse(text)` for a whole file and `parse_as(entry, text)` for a whole file,
a fragment of statements and declarations, or a list of signatures. Both return a `Parse` with the
syntax tree and its errors. `SyntaxKind`, the AST wrappers, punctuation sets, and token sets are
generated from `syntax.toml`.

## Main parts

| Path | What is in it |
|---|---|
| `src/lexer/` | Tokens, string and interpolation modes, and literal scanning |
| `src/grammar/` | One function per grammar production; writes events |
| `src/parser/` | Parser state, events, error recovery, and building the tree |
| `src/tree.rs` | The lossless `rowan` tree and token helpers |
| `src/walk.rs` | Going through a tree without making its nodes, which takes a fraction of the time |
| `src/ast/` | Typed accessors for nodes; `generated.rs` is written by `xtask` |
| `src/parse.rs`, `src/error.rs` | The public parse result and syntax errors |
| `syntax.toml` | The source of truth for token and node kinds |

## What callers rely on

- Parsing never fails. Errors are values in `Parse::errors`, sorted by their place.
- The tree is lossless: printing its root gives back the original text exactly (ARC-05).
- The same text always gives the same tree, with no dependency on other files (ARC-06).
- An error range lies on character boundaries in the original text.

- `is_whole` says whether the end of a declaration was found. If not, later steps read what is there,
  for an editor, and report nothing about it (ARC-02).

## Heads-up when changing it

- **Change `syntax.toml`, then run `cargo xtask codegen`.** Do not edit `kind/generated.rs` or
  `ast/generated.rs` by hand.
- **Add trivia back through the tree builder.** Comments and whitespace must not disappear, and
  the formatter depends on their exact original placement.
- **Recovery must make progress.** Every error path must consume a token or the parser reaches an
  unfinished node. Recovery exists so users see all mistakes at once, not to guess meaning.
- **Deep nesting is an error, not a crash.** Keep the depth limit and its `ARC-20` diagnostic when
  adding recursive grammar rules.

## Tests

`tests/cases/` holds valid and invalid files and fragments. `tests/it/` checks their parse
results, error positions, token kinds, and tree shapes. Property tests feed arbitrary text and
tricky token pieces and check that the tree always prints back to the input. One test checks that
deep nesting is refused cleanly.

From `compiler/`:

```text
cargo nextest run -p asterion-syntax --locked
```
