# `asterion-spec`

`asterion-spec` gives the compiler a typed handle for every rule in the language specification.

`SpecRule` has one constant for each rule in `design/spec/`, such as `SpecRule::TYP_15`. A
diagnostic names its rule with a `SpecRule` rather than with text, so code cannot report a rule
that was never written or was later withdrawn (STD-15). `asterion explain` uses the same
constants to print the rule's text.

## How it works

`cargo xtask codegen` reads `design/spec/` and generates `src/generated.rs`. For each rule it
writes a constant holding the rule's ID and its Markdown text. Withdrawn rules are left out.

`SpecRule` itself offers:

- `id()`: the ID without brackets, such as `MOD-05`;
- `text()`: the rule as written in the specification;
- `mistake()`: a wrong and a right program for it from `docs/9-mistakes.md`, which has the most common rules;
- `from_id(...)`: find a rule by ID, ignoring case and surrounding brackets;
- `ALL`: every rule in the order of the specification.

## Heads-up when changing it

- **Do not edit `src/generated.rs`.** Change the specification and run `cargo xtask codegen`.
  `cargo xtask check` fails if generated files are out of date.
- **A new rule needs a test.** `cargo xtask spec-coverage` lists rules with no test. A rule that
  cannot be tested as a program or Rust test belongs in `design/spec/untestable.toml` with a
  reason.
- **This crate has no behavior.** Keep it to the rule table so it stays usable by every stage.

## Tests

The unit tests cover lookup and display of rule IDs. From `compiler/`:

```text
cargo nextest run -p asterion-spec --locked
cargo xtask spec-coverage
```
