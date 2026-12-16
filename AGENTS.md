# Working on Asterion

Asterion is a strict ML-family language. `design/` says what it is, and `compiler/` implements it. Current milestone: see `design/plan/implementation-plan.md`.

## Commands
| Command | Use |
|---|---|
| `just quick` | Before every commit. Formatting, patterns, spelling, repository rules |
| `just check` | Before a change is done. The same plus Clippy, dependencies, and tests |
| `just fmt` | Formats the code |
| `just formal` | Builds the Lean proofs |
| `just tools` | Installs the tools |
| `cargo xtask codegen` | In `compiler/`, after changing `design/spec/` |
| `cargo xtask ratchet` | In `compiler/`, after improving a number in `ratchet.toml` |
| `cargo xtask spec-coverage` | In `compiler/`, lists the rules without a test |

## Where things are
| File | Content |
|---|---|
| `design/spec/` | The language. Every rule has an ID such as `[MODE-09]` |
| `design/engineering/01-workspace.md` | Crates, and which may use which |
| `design/engineering/02-coding-standards.md` | How the Rust code is written |
| `design/engineering/04-testing-ci.md` | Which kind of test to write |
| `design/engineering/05-compiler-patterns.md` | How passes, IRs, and diagnostics work |
| `design/engineering/06-workflow.md` | How to change the language or the architecture |
| `design/decisions/` | Why things are the way they are |

## Rules that matter most
1. The specification comes first. If code and specification disagree, the code is wrong until the specification is changed on purpose.
2. A crate depends only on what `compiler/layers.toml` allows.
3. Nothing crashes on user input: no `unwrap`, `panic!`, or `[ ]` indexing. Report a diagnostic, or use `ice!` for bugs in the compiler.
4. Output never depends on hash order, time, or the machine.
5. A test names the rule it checks: in the file name under `tests/conformance/`, or as `// [ARC-22]` above a Rust test.
6. Never make a check pass by weakening it. Changes to lints, limits, ratchets, snapshots, or existing tests are shown separately and approved by a person.
7. New dependencies and new crates need a record in `design/decisions/`.
