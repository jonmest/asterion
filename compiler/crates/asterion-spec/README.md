# `asterion-spec`

`asterion-spec` gives the compiler a typed handle for every rule in the language specification, and
the names of everything that the compiler knows of the standard library.

`SpecRule` has one constant for each rule in `design/spec/`, such as `SpecRule::TYP_15`. A
diagnostic names its rule with a `SpecRule` rather than with text, so code cannot report a rule
that was never written or was later withdrawn (STD-15). `asterion doc` uses the same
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

`library` has the paths of the modules that the compiler knows (`library::paths`), the declarations in
them (`library::names`), and lists of what `deriving` writes and of the modules with the functions of a
type (WS-16). `between` has the modules that belong to two others, such as `Uuid` in JSON. When a module of the library moves, its line in `paths` is the only one of the compiler
that changes. When a declaration moves to another module, its line in `names` is.

## Heads-up when changing it

- **Do not edit `src/generated.rs`.** Change the specification and run `cargo xtask codegen`.
  `cargo xtask check` fails if generated files are out of date.
- **A new rule needs a test.** `cargo xtask spec-coverage` lists rules with no test. A rule that
  cannot be tested as a program or Rust test belongs in `design/spec/untestable.toml` with a
  reason.
- **This crate has no behavior.** Keep it to the two tables so it stays usable by every stage.
- **Do not write a path of the library anywhere else in the compiler.** The test
  `everything_that_the_compiler_knows_of_the_library_is_there` of `asterion-compile` only sees what is
  in the table.

## Tests

The unit tests cover lookup and display of rule IDs. From `compiler/`:

```text
cargo nextest run -p asterion-spec --locked
cargo xtask spec-coverage
```
