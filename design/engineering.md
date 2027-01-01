# How We Build the Compiler

The rules we follow, and which tool checks each one. The IDs appear in comments and error messages. How the compiler works is explained in `docs/2-compiler.md`.

Our Rust code follows the [Google Rust Style Guide](https://google.github.io/styleguide/rustguide.html), except its rules that are marked for Chrome or Fuchsia. Read it before writing Rust. The rules below come on top of it, or say how we check a part of it.

## Structure
- **[WS-01]** All crates share the versions and lint settings in `compiler/Cargo.toml`.
- **[WS-13]** `compiler/layers.toml` lists what each crate of the compiler and of the runtime library may use, and which of our crates only its tests may use. A new crate or a new entry needs a decision record. *Checked by `cargo xtask check`.*
- **[WS-14]** A folder has at most 12 files. With more, they are grouped into folders. `lib.rs` and the main file of a folder only list what is inside, with `mod` and `use`. *`cargo xtask check`*
- **[WS-15]** Every crate in `compiler/crates/`, `compiler/runtime/`, and `compiler/runtime/crates/` has a `README.md` next to its `Cargo.toml`. It says what the crate is for, how its main parts fit together, what callers rely on, and how to run its tests. A change that alters any of those updates the README too.
- **[WS-16]** What the compiler knows of the standard library by name is in one table, `compiler/crates/asterion-spec/src/library.rs`: the paths of modules, and the declarations in them. What the code of `deriving` names is beside it in `deriving.rs`, with the paths of the table. No other file of the compiler has such a path, so a module that moves is one line. Only the table of `[PKG-03]` names modules as well, because it is a part of the language. *A test in `asterion-compile` looks for everything in the table, and `cargo xtask check` for each module that a message, a comment, a document, or the specification names.*
- **[PAT-02]** The outside of a function (its name and types) is handled separately from its inside. Changing the inside never affects other functions.
- **[PAT-01]** Later steps refer to code by a number within its declaration, not by its position in the file. A new comment therefore changes nothing for them.
- **[PAT-12]** A message is data: a rule, a place, and text. Only `asterion-render` turns it into something to look at.
- **[PAT-17]** A feature that is not finished is rejected with "not supported yet".

## Code
- **[STD-02]** Nothing can crash on user input: no `unwrap`, `expect`, `panic!`, or `[ ]` indexing. The one exception is `Arena`. *Clippy*
- **[STD-03]** `ice!` reports a mistake in the compiler itself without crashing. A crash is never caught with `catch_unwind`. *ast-grep*
- **[PAT-06]** Code that could not be understood is marked as an error. Making such a mark requires `ErrorReported`, which only reporting an error returns.
- **[STD-06]** A lint is only switched off for one place, with a reason. *Clippy*
- **[STD-07]**, **[PAT-03]** Trees are stored as lists of nodes that refer to each other by number. Names are stored once and compared by number.
- **[STD-09]**, **[STD-10]** No `HashMap` or `HashSet`. `UnorderedMap` finds things but cannot list them, so its order can never show up in the output. *Clippy*
- **[STD-12]** Only the command line reads files, the clock, or the environment. *Clippy and ast-grep*
- **[STD-13]** Only the command line prints. *Clippy*
- **[STD-14]** Steps have no hidden state, such as `RefCell` or global variables. *ast-grep*
- **[STD-15]** A message names its rule with `SpecRule`, never with text.
- **[STD-16]** Every kind of number with a meaning has its own type, such as `ExprId`. *ast-grep*
- **[STD-17]** Errors are types that say what went wrong, never text. *ast-grep*
- **[STD-19]** No `as` conversions. *Clippy*
- **[STD-20]** Text for users never comes from `{:?}`. *ast-grep*
- **[STD-21]**, **[GRD-14]** Limits: 60 lines and 5 parameters per function, 500 lines per file without tests. A pair does not make two parameters count as one. *Clippy, ast-grep, and `cargo xtask check`*
- **[STD-22]** A loop is a `for` loop, not `for_each`. If finding its items needs closures, that happens before the loop and gets a name. *ast-grep*
- **[STD-23]** The lifetime of a type is named after what the type borrows, as in `Context<'program>`. *ast-grep*
- **[STD-24]** Types are imported and used by their name. Functions from other files are called with the name of the file, as in `written::function_types(...)`. *Clippy and `cargo xtask check`*
- **[STD-25]** A field that other files can see is never a pair or a list of pairs. A struct gives both parts a name. *ast-grep*
- **[STD-26]** Messages start with a lowercase letter and have no full stop at the end. *ast-grep*
- **[STD-27]** A person on their first day sees a message, their own code, and nothing else, and knows within five seconds what is wrong and what to write. This holds for messages of the compiler, panics, failures of the library, and what the commands print. So a message
  - uses the words of who wrote the code, and never says how the compiler works or searches;
  - names the concrete thing: both types, the number and the limit, the function or the file that asks for something. "`300` is too large for `u8`, which ends at 255", and not "this number does not fit". Not "is needed here" or "is expected", but by what;
  - shows the code to write if there is one likely answer, as "add `deriving (Eq)` to its declaration";
  - has no word that could mean several things, such as *fit*, *stand*, *hold*, *belong*, *place*, or *reach*. It says too large, does not match, is missing, or is out of date instead;
  - is about one mistake. A text that is used for several is made into several, and texts that are about the same mistake are made in one place, such as `Primitive::outside` for numbers and `subject` in `needed.rs` for what asks for a type.

  *`cargo xtask check` refuses the words that never help, in `xtask/src/messages/`. The rest is read by a person.*
- **[PAT-05]** The parser first makes a list of events, and then a tree from them.
- **[PAT-08]**, **[GRD-08]** Repetitive code is generated by `cargo xtask codegen`. Only generated code is left unformatted. *`cargo xtask check` reports files that are out of date, and ast-grep code that is left unformatted.*

## Tests
- **[TST-02]** Most tests run inside the process. Only a few start the `asterion` program.
- **[TST-06]** Random code never crashes the parser, and formatting never changes what code means.
- **[TST-13]** Libraries are optimized in test builds, and the compiler itself a little (`opt-level = 1`), because that makes tests faster.
- **[TST-17]** Editing one place does not change the results for others.
- **[GRD-17]** A test names the rule it checks in a comment above it, as in `// [MOD-05]`. `cargo xtask spec-coverage` lists rules without one.

## Checks
- **[GRD-05]** `just check` runs everything, and GitHub runs the same.
- **[TST-09]**, **[TST-10]** Random tests are short in `just check` and long every night. Every night Miri also runs the tests of the memory of objects with 64 orders of their threads (`just miri`), because x86-64 hides an order of memory that is too weak for arm64.
- **[GRD-06]**, **[GRD-07]** `cargo xtask check` compares crates with `layers.toml`, and the generated rules with `design/spec/`.
- **[GRD-15]** `compiler/ratchet.toml` contains numbers that may only go down, such as rules without a test. `tests/abstractions/costs.txt` has what an abstraction costs beside the same thing by hand (decision 0137). `compiler/runtime/border.txt` has how many instructions a call of each function of the runtime library takes, and `just border` compares (decision 0127).
- **[GRD-16]** A `TODO` or an ignored test names an issue. *ast-grep*
- **[GRD-18]** `cargo xtask exceptions` lists every lint that was switched off.
- **[GRD-19]** All Asterion code in the documents has to parse, and that in the README and in `docs/` for people who write programs has to do what the text says. A block under a line `<!-- file: path -->` is that file, and one under `<!-- from: path -->` a part of it, where an empty line stands for what is left out. All other blocks are compiled and run by the tests in `asterion-cli/tests/it/library/documents/`, which also run the commands in the documents. `documents.rs` there lists the comments that a block can have, such as `<!-- wrong: TYP-15 -->` for a mistake.

## Changing Things
- **[WFL-01]** The specification is changed first, then the code.
- **[WFL-02]** **A new rule** says which problem it solves, shows it in a real program, and lists the existing rules it touches. If no program needs it, it goes to `later/` or nowhere.
- **[WFL-03]** **One way to do each thing**, or a written reason for two.
- **[WFL-04]** Decisions that are hard to undo get one page in `decisions/`. This includes new crates, new libraries, and changed limits.
- **[WFL-07]** Before each step, we say roughly how much code it will be and what it makes possible.
- **[WFL-10]** A check is never weakened to make it pass. Changes to lints, limits, ratchets, snapshots, and existing tests are shown separately and approved by a person.
- **[WFL-12]** After each step, there is a round that only removes and simplifies.
