# `asterion-cli`

`asterion-cli` builds the `asterion` command. It is the outer driver of the compiler: it handles
the command line, reads and writes files, finds packages, calls the compiler libraries, and starts
the program: a native executable, or Node with the JavaScript of a page.

Everything below it is a library. This crate is the only part of the compiler allowed to read
files, look at the environment or clock, and print (STD-12, STD-13).

## Main commands

- **`check`** shows the errors and warnings of a package with its tests, and builds nothing. It
  compiles with `Files::Everything`, and shows each problem of a workspace once.
- **`test --coverage`** compiles code that notes where it was (`program::Code::Covered`), and shows
  what the tests reached (`tools/coverage.rs`).
- **`--watch`** of `check` and `test` starts `asterion` again without it after each change
  (`tools/watch/`). `dev` uses the same code to find changes and to end what it started.
- **`doc`** shows documentation, which `asterion-doc` makes from the source text, in the terminal or as
  a website in `dist/doc`. The examples that `asterion-doc` finds in comments are compiled with the
  tests, as `Excerpt`s (`program/sources.rs`). For the ID of a rule, it prints the rule, after a wrong and a right program for it if `docs/9-mistakes.md` has them.
- **`new`** creates a new program, library, page, or app. **`fmt`** formats files or
  checks them. **`audit`** reports what dependencies
  can do, where the program reaches it, and what `asterion.toml` allows.
- **`build`, `run`, `test`** compile the package in a folder. `packages/search/targets.rs` says for
  which target, from `asterion.toml` and `--target` (PKG-03); `linux-x64` or `linux-arm64` names
  another machine.
  `build --image` writes a container image of the executable.
  `run -` takes the program from the standard input (`program/input.rs`), as a file or as a few lines.
- **`debug`** builds a native program for a debugger, and starts gdb or lldb with the scripts in
  `build/debug/` (PRG-76). With `--dap`, an editor speaks with gdb.
- **`dev`** runs a native program from memory, and starts it again when a change gives another one
  (`build/dev/program.rs`, CMD-08). Or it builds and serves a page, rebuilds after changes, and reloads
  connected pages or shows their errors. It can pass requests to a backend under `--api`.
- **`api write|check`** make the file beside each effect with an `api` (`changes/connections.rs`), and keep
  `api.lock` (`changes/api.rs`). **`publish`** and **`update`** compare public surfaces, make the Git tag of a
  new version, and move packages from Git to newer versions.
- **`lsp`** starts the language server on the standard streams, giving it the disk-backed
  `Host` from `packages/editor/host.rs`. `packages/editor/copies.rs` writes the copy of the standard
  library that the editor shows, and removes those of other versions that nobody uses.

## How a build or run is driven

1. **Find packages.** `packages/search/nearest.rs` finds the package around the folder or the file
   that a command gets (PKG-32). `packages/` reads `asterion.toml`, workspaces, dependency paths,
   `asterion.lock`, and fetched Git checkouts. `search/find.rs` finds the full package graph, and
   `search/choices.rs` chooses one version of each package that is asked for by version.
2. **Compile to Core.** `program.rs` collects `Source` values and calls
   `asterion_compile::compile_packages` (including test files when compiling tests), then prints
   diagnostics with `asterion-render`. It records foreign folders, packages, what they may do, and
   build hashes.
3. **Choose a target.**
   - **For the browser:** `asterion_js::start` or `tests` produces a module. `run` and `test` send it
     to Node, using its environment or a temporary file if it is too large. `build` writes
     `dist/main.js`, foreign folders, an `index.html` if needed, and
     `build.json`.
   - **Native:** `build/native/executable.rs` takes the Core `Program`, lowers it with `asterion_mir_lower::lower`,
     verifies the lowered form with `asterion_mir_verify`, adds counts with `asterion_mir_counts`,
     verifies the counted form, calls
     `asterion_codegen_native::compile`, reads the prebuilt start program that `build/native/starts.rs`
     chooses, and joins
     them with `asterion_codegen_native::executable`. `run` becomes the program, which it starts from
     memory; `test` does the same and enables the runtime's object checks.
   - **Image:** `build/image/` gathers the files, certificates, and commit (`content.rs`), makes
     the tar files (`tar.rs`) and the JSON that names them by their hashes (`layout.rs`), and
     writes one file and `build.json`. `settings.rs` reads `[image]`.
4. **Finish.** The exit code is the program's, or failure if diagnostics prevented a program.

The only places that touch the filesystem or processes are the modules under this crate: `disk.rs`
is the single module allowed to read and write files, and `run.rs`, `build/dev/`, `packages/git/`
and the native runner start external programs.

## Main parts

| Path | What is in it |
|---|---|
| `src/main.rs` | Starting the command that the arguments name |
| `src/command_line.rs` | What `asterion` accepts, and what `--version` says; `build.rs` asks Git for the commit |
| `src/tools/` | What is said about a mistyped command (`mistyped.rs`), `check`, `doc`, and `fmt`, and the table of `test --coverage` |
| `src/tools/watch/` | `--watch`: which files changed, and which tests can have another result. `current.rs` holds the program that `dev` runs, and ends both after Ctrl-C |
| `src/program.rs`, `src/program/` | Turning a folder into packages, sources, and a `Compilation` |
| `src/run.rs`, `src/test.rs` | Running the JavaScript of pages and of their tests with Node |
| `src/build/` | `build`, page files, `build.json`, and the `dev` server |
| `src/build/native/` | The native pipeline from compile to executable, and starting it |
| `src/build/debug/` | `debug`: finding the debugger, starting it, and the scripts in Python that show values, calls, and tasks |
| `src/build/dist.rs`, `src/build/record.rs` | The folder `dist` and its `build.json`, for every kind of build |
| `src/build/image/` | The container image of `build --image` |
| `src/packages/manifest/` | Reading `asterion.toml`, and messages with the line of what is wrong in it (`mistake.rs`) |
| `src/packages/` | Manifest, lock file, workspaces, Git fetching, search, layers, versions, new packages |
| `src/changes/` | API and public-surface comparison for `api`, `publish`, and `update`, and modules from `.proto` files for `proto` |
| `src/audit/` | Which system effects the program needs of its dependencies (`needs.rs`), and whether their lines allow them (`lines.rs`) |
| `src/disk.rs`, `src/text.rs` | File access and small terminal message helpers |

## Heads-up when changing it

- **Keep logic out of the CLI when a library can own it.** Parsing, checking, lowering, and
  analysis belong in compiler crates; reading packages and choosing targets belong here.
- **Only `disk.rs` should do file I/O.** New file access goes through it so the exception stays
  reviewable and the language server can use its own `Host`.
- **The folder of a package can come from a stranger** (PKG-10). Write into it with
  `disk::write_inside` or `disk::replace`, take files along with `disk::read_inside`, ask Git about
  it with `packages/git/`, which uses no setting of the repository that starts a program, and
  print with `text::errors` and `text::output`, which show what would change the terminal as code.
- **Native builds need the runtime library.** `asterion` finds `asterion-start`,
  `asterion-start-plain`, or `asterion-start-kafka` next to itself, as `build/native/starts.rs` chooses, or
  the file at the path in `ASTERION_RUNTIME`. `just runtime` puts the first two in `target/debug` and
  `target/release`, and `just runtime-kafka` the one with the client of Kafka. Those for another machine have its name at the end
  (`just runtime-for`).
- **Debug switches are read here.** `ASTERION_DEBUG_CORE`, `ASTERION_DEBUG_MIR`,
  `ASTERION_DEBUG_CLIF`, `ASTERION_CHECK_MIR`, `ASTERION_CHECK_OBJECTS`, and debug-only `ASTERION_COUNT_SLIP` and `ASTERION_FOR_DEBUGGER` affect
  compiler or runtime checks without changing the language.
- **Do not let ordering depend on the filesystem.** Sort package files, foreign files, and
  diagnostic output so builds are reproducible.

## Tests

Most compiler tests are in-process (TST-02); this crate's integration tests run the real
`asterion` binary for flags, exit codes, and complete workflows. They cover `doc`, `fmt`,
builds, `run`, `test`, `dev`, packages, Git, conformance programs, native object-count checks,
and random programs compared across targets. `tests/it/library/suites/` runs the public test suites in
`tests/suites/`, and `tests/it/library/documents/` compiles and runs the code
in the documents (GRD-19). Native tests need the runtime library.

From the repository root:

```text
just runtime
cd compiler
cargo nextest run -p asterion-cli --locked
```

`just check` runs all checks and the full test suite. The tests that run programs with Kafka need
`just runtime-kafka` as well, and those with a debugger need gdb or lldb. Both say when they are
skipped.
