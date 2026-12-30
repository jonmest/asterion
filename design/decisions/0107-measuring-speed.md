# 0107 — Measuring Speed

**Date:** 2026-12-30

**Status:** Decided. It is in `benchmarks/`, and `just bench` runs it.

## Context
Speed was measured with programs that somebody wrote for one question and threw away. The numbers could not be compared a week later, and each showed what its author was looking for. The largest fault of the day, that an array which goes through a function is copied each time, was found by chance.

## Choice
**About sixty programs in Asterion, Rust, Go, and Node stay in the repository,** in groups from single operations to whole services. The groups and the rules of fairness are in `benchmarks/README.md`. Ideas are from known collections, and no code is.

**`just bench` runs a program in Python that needs only its standard library.** The checks of the specification already need Python. We looked at `cargo xtask bench`: it would bring starting processes, choosing cores, and Docker into a crate whose lints are made for the compiler, and it would be built before each run. A command of `asterion` would be something for users that only we need.

**Programs measure their own rounds.** A file in `shared/` for each language runs the work until the time is over and writes a line for each round. Measuring from outside would add the start of Node to each number.

**The core that is most quiet, and turns between the languages.** The machine is somebody's desktop. Waiting until it is quiet would mean never to measure. What was noisy is marked and not left out.

**Time decides nothing by itself.** No test, no ratchet, and nothing on GitHub looks at it. The number of objects that a program makes does not depend on the machine, so it can be a ratchet later. It is written down already.

**One test builds and runs each of our programs with a tiny size** and compares the result with `programs.txt`. So they do not rot when the language changes. Rust, Go, and Node are compared by the command only, because not everybody has them.

**`sweep` is an ordinary program,** with a case for each public function of the basic types. A test reads the names of the functions from the library and fails if one has no case. It takes each case with few and with many items, because that shows a wrong algorithm on every machine.

**Some programs are held back.** Whoever makes the compiler faster looks at the programs of a measurement again and again, and in the end the compiler is fast for these. So eight programs are neither read nor run by those who do this work.

## Libraries
They are only in `benchmarks/`, and nothing that we ship has them.

| Language | Library | For |
|---|---|---|
| Rust | `serde`, `serde_json`, `csv`, `regex`, `base64`, `sha2` | Formats, for which Rust has nothing in its standard library |
| Rust | `tokio`, `rayon` | Tasks, and all cores |
| Rust | `axum`, `deadpool-postgres`, `askama`, `rand` | Only the service, with the feature `services` |
| Go | `pgx` | Only the service |
| Node | `pg` | Only the service. It is not loaded by itself |

`wrk` makes the requests. It is a known program, and one of our own would have to be measured first.

## What we did not choose
- **Existing collections as they are.** Their programs are made to win: they have vector instructions, `unsafe`, and memory of their own.
- **The time of the whole process.** For Node, half of it would be its start.
- **Counts of instructions.** Most systems do not allow them without a change by an administrator. The README says how.
- **A service of GitHub that keeps numbers.** Its machines differ from run to run by more than what we look for.

## Reconsider if
- The numbers of objects are stable for some months: then they become a ratchet.
- Somebody has a machine that does nothing else: then a run each night can be compared.
