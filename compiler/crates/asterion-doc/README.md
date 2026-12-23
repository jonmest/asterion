# `asterion-doc`

`asterion-doc` makes the documentation of packages: what their modules offer to others, with the
comments above it (CMD-06), and the examples in these comments, which are tests (CMD-05).

It works on source text alone, and knows nothing of the checker, so a program with mistakes has
documentation too. It reads and writes no files.

## How it works

1. **Read.** `read` takes the text of modules that can use each other and gives a `Module` for each:
   its comment, and its public declarations with their comments, their code without what only the
   module has to know, the traits that a type implements (`traits.rs`), and the operations of effects.
   An index has what it passes on, in its groups, and modules without anything for others are left
   out (`reading.rs`, MOD-34).
   `names.rs` keeps the imports, which say what a type name in the code means.
2. **Find.** `find` takes a name as code writes it, or words, and gives what has the name, what has it
   as another name (`/// also: ...`, MOD-32), or what has the words, the best ones first.
3. **Show.** `terminal` writes plain text, `markdown` one page with all modules, and `website` the
   files of a website. `asterion doc` uses the first and the last one, and `cargo xtask codegen` the
   second one for `docs/4-library.md` and `docs/6-pages.md`.

`examples::find` gives the lines and the name of each example of a file. The command line passes them
to `asterion_compile::Excerpt::example`, which makes a test of each.

## Main parts

| Path | What is in it |
|---|---|
| `src/modules.rs` | `Module`, `Item`, and their groups |
| `src/reading.rs` | Reading modules, with what an index passes on |
| `src/names.rs`, `src/traits.rs` | What a type name means, and which traits a type implements |
| `src/search.rs` | Finding something by its name or by words |
| `src/examples.rs` | The examples in comments |
| `src/terminal.rs`, `src/markdown.rs` | The forms for a terminal and for `docs/` |
| `src/website/` | The website: its pages, code with colors and links, Markdown as HTML, the style, and the script of the search |

## Heads-up when changing it

- **All text can come from a stranger** when a package comes from Git. Everything in the website goes
  through `markup::escaped`, and only links to `https://` become links.
- **The website loads nothing from elsewhere** and works without a server, so the names for the
  search are a script.

## Tests

The tests are next to the code. `asterion-cli/tests/it/tools/doc.rs` runs the command, and
`asterion-cli/tests/it/library/examples.rs` the examples of the standard library.

```text
cargo nextest run -p asterion-doc --locked
```
