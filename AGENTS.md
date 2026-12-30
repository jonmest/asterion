# Working on Asterion

Asterion is a strict ML-family language. Start with `docs/`. `design/` says what the language is, and `compiler/` implements it. `design/plan.md` says what is next.

## Commands
| Command | Use |
|---|---|
| `just quick` | Before every commit. Formatting, patterns, spelling, repository rules |
| `just check` | Before a change is done. The same plus Clippy, dependencies, and tests |
| `just fmt` | Formats the code |
| `just suites` | Runs the public test suites in `tests/suites/`, and prints a table |
| `just bench` | Measures the programs in `benchmarks/` against Rust, Go, and Node, and prints tables |
| `just formal` | Builds the Lean proofs |
| `just tools` | Installs the tools |
| `just install` | Installs `asterion`, and `ast` as a short name for it |
| `just dist` | Makes the files of a release in `compiler/target/dist` |
| `cargo xtask codegen` | In `compiler/`, after changing `design/spec/` or `stdlib/src/` |
| `cargo xtask ratchet` | In `compiler/`, after improving a number in `ratchet.toml` |
| `cargo xtask library` | In `compiler/`, lists what in the standard library breaks a principle of decision 0074. `--shorten` takes out of `stdlib/not_yet.txt` what is right by now |
| `cargo xtask spec-coverage` | In `compiler/`, lists the rules without a test |
| `cargo xtask random-programs --seed <n> --count <k> --out <folder>` | Writes random test programs into a folder |

## Where things are
| File | Content |
|---|---|
| `docs/` | Explanations of the language, the compiler, and all technical words |
| `design/spec/` | The language. Every rule has an ID such as `[MOD-05]` |
| `design/later/` | Ideas that are not part of the language now. Do not implement them |
| `design/engineering.md` | How the Rust code is written and checked |
| `design/decisions/` | Why things are the way they are |
| `benchmarks/` | Programs that show how fast ours are. Whoever works on speed leaves `benchmarks/held-back/` closed |

## Rules that matter most
1. The specification comes first. If code and specification disagree, the code is wrong until the specification is changed on purpose.
2. A crate depends only on what `compiler/layers.toml` allows.
3. Nothing crashes on user input: no `unwrap`, `panic!`, or `[ ]` indexing. Report a diagnostic, or use `ice!` for bugs in the compiler.
4. Output never depends on hash order, time, or the machine.
5. A test names the rule it checks: in the file name under `tests/conformance/`, or as `// [ARC-22]` above a Rust test.
6. Never make a check pass by weakening it. Changes to lints, limits, ratchets, snapshots, or existing tests are shown separately and approved by a person.
7. New dependencies and new crates need a record in `design/decisions/`.
8. Before adding a rule to the language, search for existing ones about the same thing. A rule that no program needs goes to `design/later/` or nowhere.
9. A commit does one thing and includes its tests: a few hundred lines, not counting generated files. The message says what changed and why, without plan steps or bare rule IDs.
10. Write documents and messages in plain words. A technical word has to be in `docs/3-words.md`.
11. Before writing Rust, read the [Google Rust Style Guide](https://google.github.io/styleguide/rustguide.html) and `design/engineering.md`. The checks cover only a part of them.
