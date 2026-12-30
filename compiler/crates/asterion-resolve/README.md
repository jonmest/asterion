# `asterion-resolve`

`asterion-resolve` finds out what every name in a program means, and turns each declaration into
a form with all names bound.

Its input is parsed files plus the module map and a symbol table. Its output is:

- for each file, an `ItemTree` and a `ModuleScope`;
- for each declaration, a `Signature` and, if it has code, a `Body`;
- diagnostics for names that cannot be resolved.

It works without types. Whether an expression type-checks, which trait implementation applies, or
which effects a call has are questions for `asterion-check`.

## How it works

The work is split into rounds so that an edit repeats as little as possible (PAT-02):

1. **List declarations per file.** `modules/item_tree.rs` records imports, item names, and item
   kinds without looking into bodies. Editing code inside a function leaves this unchanged.
2. **Find names per module.** `modules/module_scope.rs` builds what each module declares and
   imports, adds the prelude, and reports missing, ambiguous, or unused imports. Related files
   handle visibility, package boundaries, layers, and spelling suggestions, and `modules/checks/` import cycles, unused imports, and indexes. `modules/passed_on.rs` follows `pub import`: `Program::given` is what a module has under a name, also if it only passes it on (MOD-33), and `Modules::place_of` the module that others import a declaration from (MOD-34). `modules/elsewhere.rs` finds a name in the
   modules that a file could import, for the message that shows the import to write (MOD-31).
3. **Resolve declarations and bodies.** `signature.rs` resolves types, bounds, and effects in a
   declaration. `code/` resolves the body into arenas with `ExprId`, `PatternId`, and `LocalId`.
   Type-independent shorthand is written out here: pipelines become calls, a call with a gap becomes a closure after
   what is worked out before it (`code/gaps.rs`), `.title` becomes a call with the two functions that read and
   replace the field (`code/paths/named.rs`), grouping parentheses
   disappear, labeled arguments get their values, and patterns get a canonical tree.
4. **Write derived declarations.** `derive/` creates the implementations and declarations that
   `deriving` asks for, such as `Eq`, `Ord`, `Debug`, and remote effect support. What it writes for
   other programs uses the names for the outside, which `types/outside.rs` finds for each field and
   variant, in the way that `types/styles.rs` reads after each trait (TYP-67).

A name for several traits, such as `Codec`, can come from another module, so what it derives is only
known after the second round. `TraitNames` finds what all these names stand for, `AfterDeriving` what
they add to a file, and `declarations_with` makes the declarations again for the few files where
this matters (TYP-101).

Resolved code contains IDs, not source positions. `SourceMap` records where each declaration and
node came from, and only diagnostics need it (PAT-01). Whitespace and comments do not take node
numbers.

## Main parts

| Path | What is in it |
|---|---|
| `src/modules/` | Imports, item trees, module scopes, packages, layers, cycles, indexes, suggestions, the other names in comments (`other_names.rs`), and what a dot finds for a type (`of_types.rs`) |
| `src/signature.rs` | Declarations without their bodies |
| `src/code/` | Bodies and patterns with every name bound |
| `src/derive/` | Implementations and declarations written by the compiler |
| `src/types/` | Written types, effect rows, copies, and mode markers before checking |
| `src/lowering.rs` | State and helpers shared by signature and body resolution |
| `src/source_map/` | The declarations of a file, the numbers of their nodes, and their ranges in the text |
| `src/operations.rs` | Operations of effects and what `deriving (Remote)` sends |

## What callers rely on

- Every name in a `Body` points to a specific definition, local, or error marker. Later stages
  never look names up again.
- Declarations are independent once signatures and module scopes are known. An edit inside a
  body does not change other declarations or any signature.
- Numbering ignores whitespace and comments. Adding a comment changes no resolved result.
- Syntax errors become `ErrorReported` markers while resolution continues, so later stages can
  still work with the parts that are intact.

## Heads-up when changing it

- **Look up names with `Program::given`, not in an `ItemTree`.** The tree has only what the file
  declares. Paths in messages come from `Modules::path_to`, which names the index.
- **Only resolve what names mean.** Type-dependent decisions, including choosing traits or
  effects, stay in `asterion-check`.
- **Keep IDs stable and local.** `ItemId` should survive unrelated edits, and `NodeId` numbering
  starts again in each declaration. Number only nodes that carry meaning.
- **Do not store source positions in resolved data.** Use anchors and `SourceMap` so earlier text
  changes do not invalidate later stages.
- **Derived code still needs diagnostics that point at real code.** Follow how existing
  derivations attach their nodes to the type or trait declaration.
- **Ambiguity can be a valid intermediate state.** When a name stands for several effects, for
  example, resolution keeps the set and a later stage expands it.

## Tests

`tests/cases/` holds valid and invalid programs, including imports, names, traits, literals, and
visibility. `tests/it/meaning.rs` checks what names and shorthand resolve to. `incremental.rs`
checks that comments change no result and that an edit in one body changes only that body.
Property tests corrupt programs and check that they produce errors rather than compiler bugs.

From `compiler/`:

```text
cargo nextest run -p asterion-resolve --locked
```
