# `asterion-compile`

`asterion-compile` is the front-end driver: it turns source packages into checked Core.

It is a pure library with no file or terminal access. It parses files, resolves names, checks
types and effects, lowers the result to Core, and returns everything the caller can ask about the
program. The command line supplies the files; targets receive the Core `Program` afterward.

## The main entry points

- `Library::new()` reads all modules of the standard library, and `Library::for_few()` only those that
  the first program can reach. The others are only read when a message looks for a name in them
  (`library/left_out.rs`), so a mistake takes no longer than a right program. The signature of a
  declaration is read when somebody asks for it, and its code is checked and turned into Core when a
  program reaches it (`project/library/`). A `Library` can be passed to many compilations and never
  changes what a later compilation produces (STD-14).
- `Library::on(cores)` lets the compilations with it use several processors, for reading files. What they
  give is the same.
- `compile(library, sources)` compiles a single package from `Source` values.
- `compile_packages(library, packages)` compiles a program and its dependencies from `Package`
  values, with names, layers, and visibility between them.
- `compile_with(library, packages, packed)` does the same with a function that reads the files that
  `std/system/embed` puts into the program; without one, naming such a file is an error (PRG-54).
- `Excerpt` is code that is no whole file, in `Package::excerpts`: lines that are run as `main`, whose
  effects the checker finds out (CMD-04), or an example in a comment, which becomes a test. Messages
  show the text as it was written, not what the compiler added.
- `compile_with_coverage(library, packages, packed)` does the same, with code that notes where the
  program was (CMD-03). `code/scans/coverage.rs` says which places these are, and `Program::points` where
  each of them is.
- `check_with(library, packages, packed)` finds only the problems, for `asterion check`. Nobody runs the
  program, so the standard library goes through no steps for it but the signatures that it uses, and what
  its loops and handlers call if they change arrays, because a warning depends on that (EXP-07).
- `analyze(library, packages)` does the same as `check_with` and also fills an `Index` with the type and
  declaration at each place and the hints that the editor shows without writing them, for the
  language server.
- `Library::of(sources)` is the library in other files than those that the compiler brings, and
  `Library::analyze(sources, indexed)` an analysis of the library itself, for an editor or `asterion check`.
  Only the files whose text differs from the library run through the steps again
  (`library/looked_at.rs`). `Library::compare` says whether that is enough.
- `connections(package)` only reads the files of a package, and gives the file that connects both sides of
  each API in it (PRG-25). It looks at no types, so the package need not compile. Every compilation makes
  these files again in the same way, and reports one that is old (`files/connections/`).
- `library()` returns the paths and text of the embedded standard library modules.
- `Compilation::declared` says what the name at a place stands for, `Compilation::uses_in` what each
  name in a file stands for, and `Compilation::can_rename` whether a declaration can have another
  name. `project/editor/names.rs` is the one search behind all of them.
- `Compilation::importable` finds names that a file could use after an import, for completion, and
  `Compilation::derivable` the traits that can stand after `deriving` without one.

All return a `Compilation`:

| Field | Meaning |
|---|---|
| `program` | Core, unless an error was reported |
| `diagnostics` | Errors and warnings, sorted by place |
| `files` | The source files that diagnostics refer to |
| `surface` | What other packages can see of the package |
| `apis` | The APIs of effects that other programs can call over a boundary |
| `audit` | What the dependencies can do, and whether they contain foreign code |
| `given` | The system effects that each declaration of a dependency gives to whoever uses it |
| `effects` | The system effects in the row of `main` |
| `unfinished` | Where the program uses `echo` and `todo` outside of its tests, which a build refuses |
| `public` | The package's public functions, values, and implementations |
| `index` | Types, definitions, outlines, completion data, and inlay hints, made by `analyze` |

## How a compilation runs

1. **Parse every file.** Each file is parsed on its own and its syntax errors become
   diagnostics. The modules of the standard library are parsed once into a `Library`.
2. **Resolve names.** Module scopes, signatures, and bodies are built in rounds. Changes in one
   body do not change another body or any signature. After the scopes, a file with a name for
   several traits after `deriving` gets the declarations that it stands for (TYP-101).
3. **Check the program.** Signatures and bodies are checked. What the checker finds out about the
   standard library alone holds for the program unless it adds an implementation that could change a
   trait search, which is an error. Then all of the standard library is checked again together with the
   program (`project/library/reuse.rs`).
4. **Run whole-program checks.** `endless_types`, `circular_values`, `main`, and the shapes of
   foreign calls run over all declarations of the program together. Those of the standard library are
   only among them if its code can call back into the program with types of its own.
5. **Lower to Core.** Each declaration is lowered to Core (`code/`), along with traits,
   implementations, tests, top-level values, and the start of `main`. Code that is valid but
   cannot become Core yet is reported by `code/scans/unsupported.rs` instead of being dropped.
   `Program::reach_of` then follows the calls into the standard library, whose functions are checked and
   lowered on the way (`project/library/entry.rs`). Problems in them are reported with those of the
   program. Those in the rest are found by the check of the library itself.
6. **Produce extras.** The crate also builds the public surface and API description, the
   dependency audit, unused and array-copy warnings, and optional index/outline/completion data
   and inlay hints.
   Before that, if checking found no error, `warnings/outside/` follows values from outside the
   program through its functions, each after those it calls, and warns where one reaches an
   operation that can panic for a value that it can have there (TYP-65). `outside/walk/` goes through
   the ways of the code, and `outside/possible/` has the numbers that a value can be on each.

If an error was reported, `program` is `None`. Warnings alone do not prevent Core.

## Main parts

| Path | What is in it |
|---|---|
| `src/compilation.rs` | The public entry points and `Compilation` |
| `src/library.rs` | `Library`, the files of the standard library, and what its indexes pass on |
| `src/project/` | All files of a program together; checking, reuse, lowering, index, rename, and inlay hints |
| `src/code/` | Source-level code and checked facts lowered into Core |
| `src/files/` | Source, package, dependency, and origin types, and a file after parsing |
| `src/files/module_path.rs` | Which module a file is, with `lib.ast` for a folder (MOD-01) |
| `src/files/excerpts.rs` | `Excerpt`: what is added to lines and examples, and the way back to the places in their text |
| `src/start.rs` | Finding `main`, its failures, and lowering the program start |
| `src/shapes.rs`, `src/clashes.rs` | Type parameter questions and package/module name clashes, and two files for one module |
| `src/trust/` | The system effects that a declaration gives (`given.rs`), and those and the foreign code of each dependency (`audit.rs`) |
| `src/surface/` | Public declarations, APIs, and comparisons between versions |
| `src/warnings/` | Unused parameters and functions, array copies, and values from outside that reach an operation that can panic (`outside/`) |

## Heads-up when changing it

- **Keep `Library` reusable and stateless.** It is shared across compilations and tests. A compile
  must not mutate it in a way another compile can see; tests run programs in different orders to
  prove this. What a declaration of the library becomes depends on the library alone, never on who asked
  for it first. The programs of one library share its table of names, so the numbers of names differ from
  one order to another, and nothing that comes out may depend on them.
- **Reuse is an optimization with a correctness rule.** If a program can change what checking the
  standard library would find, it must be checked again. Extend `project/library/reuse.rs` when adding
  such a way.
- **Report unsupported features as diagnostics.** A language feature that has passed the checker
  but has no Core form yet gets a `PAT-17` "not supported yet" message, never an approximate
  lowering.
- **No I/O or printing here.** The caller gives you sources and receives diagnostics and Core.
- **Keep diagnostics sorted by place.** Presentation order is part of what the CLI and editor
  expect.

## Tests

`tests/it/project.rs` compiles small programs from text, reusing one standard library per test
thread. The test modules cover Core output, valid and invalid programs, standard-library reuse
and statelessness, packages, APIs and version changes, remote effects, in-place array warnings,
index/completion data, and rename.

From `compiler/`:

```text
cargo nextest run -p asterion-compile --locked
```
