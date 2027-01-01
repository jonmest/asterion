# `xtask`

`xtask` is the repository's developer tool. It is not part of the compiler: it checks the rules
in `design/engineering.md`, regenerates files that are derived from other files, and makes
random test programs.

Run it from `compiler/` as `cargo xtask <command>`. `just quick` runs formatting, spelling,
patterns, the repository checks, and the specification checker.

## Commands

- **`check`** runs all repository checks and fails if any reports a problem:
  - generated files are up to date (`codegen check`);
  - Asterion code in `design/` and `docs/` parses, and blocks naming a file match it (GRD-19);
  - every crate has only dependencies allowed by `compiler/layers.toml` and inherits workspace
    lints (WS-01, WS-13);
  - source folders follow layout rules: at most 12 Rust files, main files only list modules and
    imports, functions are imported through their module (WS-14, STD-24);
  - non-test source files stay within 500 lines (GRD-14, STD-21);
  - no message has a word that never helps, such as "fit" (STD-27);
  - every `#[expect(...)]` has a reason, and `ratchet.toml` numbers did not rise (GRD-15, GRD-18).
- **`codegen`** writes files derived from other sources: specification rule constants in
  `asterion-spec`, `SyntaxKind` and typed AST wrappers in `asterion-syntax`, and
  `docs/4-library.md` from `stdlib/src/`.
- **`library`** compares the standard library with the principles that its code shows: folders in
  their order, one name for one thing, settings as parameters, one failure for each subject, an
  example at the top (decision 0074). What breaks one today is in `stdlib/not_yet.txt`, which only
  gets shorter: `--shorten` takes out what is right by now. `check` runs it as well.
- **`rename`** writes programs anew after names of the library changed, with `asterion-rename`. It
  needs the compiler, so it is only there with a feature: `cargo run -p xtask --features rename --
  rename`. Without it, a wrong generated file could keep `codegen` from being built.
- **`clauses <folder>...`** writes the clauses of `handle` in programs of earlier versions anew: there,
  `resume(value)` answered, and a value alone ended the `handle` (decision 0136). It knows no types, so the
  compiler has to look at the result, and it lists what a person has to look at.
- **`spec-coverage`** lists specification rules that have no test. A test is recognized by its
  file name under `tests/conformance/` or by a `// [RULE-ID]` comment above a Rust test.
- **`exceptions`** lists every suppressed lint and its reason.
- **`ratchet`** updates `compiler/ratchet.toml` after an improvement. It refuses if a number went
  up; those numbers may only go down.
- **`random-programs --seed <n> --count <k> --out <folder>`** writes random Asterion programs for
  the cross-target differential tests. With `--kind flows` they are about the order in which things
  happen: handlers, code after `resume`, `defer`, failures, and code that is left early. With `--kind
  shared`, closures and clauses change a variable while a function still reads its value.
  With `--kind floats`, they calculate with `f64` and `f32`, often with `NaN`, infinity, and `-0.0`.
  With `--kind places`, steps change something inside of a variable while somebody else has the old value, the
  position changes, or the step stops in its middle.
  With `--kind results`, functions give back records, tuples, and variants, which their callers open, keep, or give on.
  With `--kind chains`, loops hand their elements on in arrays, and many of them panic.
  With `--kind keys`, they sort values of random types with a derived order, and use them as keys of maps.
  With `--in-request`, each program runs in a request of a web server that it starts itself, and has small functions
  around it that panic for some numbers (PRG-100).

## Main parts

| Path | What is in it |
|---|---|
| `src/main.rs` | Command parsing, dispatch, and `check` |
| `src/files.rs` | Repository root, paths, and file reading/writing |
| `src/codegen.rs`, `src/codegen/` | Generation for spec rules, syntax kinds/AST, modules of the library from `.proto` files, and library docs |
| `src/spec.rs`, `src/coverage.rs` | Reading specification rules and matching them to tests |
| `src/library/` | The checks of the standard library |
| `src/messages/` | The words that no message may have |
| `src/rename/` | The files for `asterion-rename` |
| `src/layers.rs`, `src/layout.rs`, `src/sizes.rs` | Crate dependency, file layout, and size checks |
| `src/examples.rs` | Checking Asterion code blocks in documentation |
| `src/exceptions.rs`, `src/ratchet.rs` | Lint exceptions and ratcheted counts |
| `src/syntax.rs` | Turning `asterion-syntax/syntax.toml` into generated Rust |
| `src/random_programs/` | Random program generator for differential testing |

`xtask` depends only on `asterion-syntax` and a few small crates for reading TOML and JSON and
running `cargo metadata`. It must not depend on compiler stages.

## Heads-up when changing it

- **Generated files are outputs.** Never fix a generated file by hand; change the source
  (`design/spec/`, `syntax.toml`, `stdlib/src/`) and run `cargo xtask codegen`.
- **Checks are not advisory.** `cargo xtask check` fails the build. Do not weaken a check or a
  ratchet in the same change that hits it; changes to limits and checks need separate review.
- **Use the `Repository` wrapper for file access.** It finds the repository root and keeps paths
  repository-relative; the rest of the tool works with those.
- **Add a new check to `check()` in `main.rs`.** Otherwise it only runs when someone remembers
  to call it.

## Tests

Many checks have small unit tests next to them. From `compiler/`:

```text
cargo xtask check
cargo xtask spec-coverage
cargo xtask exceptions
cargo nextest run -p xtask --locked
```

`just quick` is the usual before-commit command from the repository root.
