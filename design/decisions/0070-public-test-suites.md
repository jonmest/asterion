# 0070 — Public Test Suites

**Date:** 2026-12-23

**Status:** Proposed. The owner wants a library that is correct and ready for production, and has to approve the numbers in the lists.

## Context
A review of the library found that YAML writes port 8080 as `8080.0`, that a wrong indent swallows a setting, and that TOML crashes on `None`. Its tests had not shown that, because an author tests what the author thought of. For most formats there are public suites, which others collected from the mistakes of many programs.

## Choice
- **The suites are in the repository, unchanged**, in `tests/suites/<format>/<project>`, with their licence. `SHA256SUMS` has the address, the version, and a digest of each file, and `cargo xtask check` compares them, as for the C code of `0067`. So the tests need no network, and nobody repairs a case that is in the way.
- **Only what is needed.** `tests/suites/README.md` says what was left out, and by which rule a large suite was made smaller.
- **One program for each format reads all cases** from its standard input and answers each with a line. The names of our library stand only in `tests/suites/<format>/ours.ast`, so that a new form of the library changes that file and nothing else. What is right is decided by the tests in Rust, not by our own code.
- **Two lists.** `fails.txt` has each case that is wrong today, and `refused.txt` what we refuse on purpose, each with a reason. A case that passes has to leave the first list, and one that is not there may not fail. `compiler/ratchet.toml` has the number of lines, so it can only go down.
- **A crash and an endless loop are answers like others.** The harness starts the program again after them.
- **`serde_json` may be used in the tests of every crate.** It is in the workspace already. The expected values are JSON.
- **Where there is no suite,** a second implementation is asked: the standard library of Rust while the test runs, or Python, Node, and OpenSSL once, with the results stored.

## Costs
- The repository gets 6.6 MB larger, or 1.6 MB as Git packs it. The files for cryptography are a third of that.
- The tests take about 15 seconds more.
- Someone has to take new versions of the suites. A new case that fails needs the approval of a person, as every line of `fails.txt`.
