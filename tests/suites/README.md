# Public Test Suites

What others collected for the formats and protocols of the standard library, and what our library makes of it (decision 0070). `just suites` runs all of them and prints a table. They are part of `just test`.

## What is in a folder
| File | Content |
|---|---|
| `<format>/<project>/` | Files of a project, unchanged, with their licence. `SHA256SUMS` says where they are from, and `cargo xtask check` compares them |
| `<format>/ours.ast` | The program that reads the cases. **The only file that knows the names of our library** |
| `<format>/fails.txt` | The cases that are wrong today, and what comes out |
| `<format>/refused.txt` | What the library refuses on purpose, and why |
| `shared/` | What the programs have in common: how a case comes in and an answer goes out, and `Json` in between |

What is right for a case is decided in `compiler/crates/asterion-cli/tests/it/library/suites/`, one file for each format.

## When a name of the library changes
Change `ours.ast`, and `shared/values.ast` if it is about `Json`. An answer is `Ok` with a text or `Err` with a problem. Numbers are written as text by `values.written`, so a value that keeps its digits shows them.

## When a mistake is repaired
The test says `passes now, so take it out of fails.txt`. `ASTERION_SUITES=write cargo test -p asterion-cli library::suites -- --test-threads 1` in `compiler/` writes the lists again and keeps the reasons that are there. Then `cargo xtask ratchet` lowers the number. A line that is new needs the approval of a person.

A reason that starts with `[native]` or `[browser]` is about this target only.

## The suites
| Folder | From | What is taken |
|---|---|---|
| `json/JSONTestSuite` | github.com/nst/JSONTestSuite, MIT | `test_parsing` |
| `yaml/yaml-test-suite` | github.com/yaml/yaml-test-suite, branch `data`, MIT | `in.yaml`, `in.json`, `error`, and the name, `===`, of each case. Left out: the events, and how others write the case |
| `toml/toml-test` | github.com/toml-lang/toml-test, MIT | `tests`. The harness runs those that `files-toml-1.0.0` lists, because the library reads TOML 1.0 |
| `csv/csv-spectrum` | github.com/max-mapper/csv-spectrum, BSD-2-Clause | All cases |
| `numbers/parse-number-fxx-test-data` | github.com/nigeltao/parse-number-fxx-test-data, Apache-2.0 | The four smallest files of `data`: each line has the bits of an `f32` and an `f64`, and a text |
| `numbers/every-1000th-line` | The same | `awk 'NR % 1000 == 0'` of the ten other files, which have 264 MB |
| `urls/web-platform-tests` | github.com/web-platform-tests/wpt, BSD-3-Clause | `urltestdata.json`, `toascii.json`, and the list in `urlencoded-parser.any.js`. Left out: `IdnaTestV2.json` with 314 kB, and what only a browser has, such as changing a part of a URL |
| `encodings/web-platform-tests` | The same | `base64.json` |
| `zones/changes.txt`, `links.txt` | Release 2026f of the time zone database, public domain, as Python reads it | Every change of every zone from 1850 to 2060, made by `zones/make.py`. It has to be the release of `jiff-tzdb` |
| `regex/regex-1.13.2` | crates.io/crates/regex, MIT or Apache-2.0 | `testdata` without `regex-lite.toml`. The harness leaves out cases with a setting that the library does not have, with several patterns at once, and with bytes that are no text |
| `unicode/ucd` | unicode.org, Unicode 17.0, Unicode-3.0 | `SpecialCasing.txt`, and the lines of `UnicodeData.txt` with another form, and of `DerivedCoreProperties.txt` with `Alphabetic`. The library promises nothing about what looks like one character |
| `decimal/python.txt` | `decimal` of Python | 4,000 results by chance, all pairs of 16 numbers where digits are carried, and 3,500 results with numbers of about 18 digits, made by `decimal/make.py`. The tests of the General Decimal Arithmetic have no licence that allows a copy; Python passes them |
| `compress/brotli`, `zstd` | github.com/google/brotli, MIT, and github.com/facebook/zstd, BSD-3-Clause | The files of `tests/testdata` below 12 kB, and `golden-decompression` with its errors, without one of 128 kB |
| `compress/made` | gzip 1.12, pigz 2.8, zstd 1.5.7, brotli 1.2.1, and zlib | Made by `compress/make.py`. The harness also takes parts away and changes bits |
| `tar/go` | Go 1.24.5, `src/archive/tar/testdata`, BSD-3-Clause | The tar files, and `list.json` with what Go reads in them, made by `tar/oracle.go` |
| `tar/made` | GNU tar 1.35 and `tarfile` of Python | Made by `tar/make.py`, with names and links that lead out of the folder, and files that are broken |
| `zip/go` | Go 1.24.5, `src/archive/zip/testdata`, BSD-3-Clause | The zip files |
| `zip/made` | Info-ZIP 3.0, 7-Zip, `jar`, and `zipfile` of Python | Made by `zip/make.py`, with names that lead out of the folder, and files that are broken |
| `http/requests.json` | RFC 9112 and RFC 9110 | Our own list of raw requests, with those that smuggle a second one. The known collections are under the GPL or are programs |
| `crypto/wycheproof`, `tokens/wycheproof` | github.com/C2SP/wycheproof, Apache-2.0 | One file for each algorithm that the library has, and those for JSON Web Signatures and keys |
| `crypto/argon2` | github.com/P-H-C/phc-winner-argon2, CC0 or Apache-2.0 | `src/test.c`, whose calls for Argon2id the harness reads |
| `signatures/aws-c-auth` | github.com/awslabs/aws-c-auth, Apache-2.0 | `aws-signing-test-suite` for Signature Version 4: the request, what it is signed with, and the two signatures of each case. The harness leaves out seven whose path is signed as it is, because S3 is the only service that wants that |
| `proto/protobuf` | github.com/protocolbuffers/protobuf 21.12, BSD-3-Clause | The two files with the messages of the conformance tests |
| `proto/cases.txt` | The conformance tests of the same version | Their runner is a program in C++, so `proto/make.py` wrote down what it sends, and what the package for Python answers, which passes all 2,017 cases with bytes and JSON. The text format is left out, because the library does not have it |

`collections` has no cases of others: `ours.ast` carries out scripts by chance on arrays, maps, sets, queues, and texts, and `collections.rs` compares each step with `Vec`, `BTreeMap`, `BTreeSet`, and `str` of Rust. `ASTERION_SCRIPTS=4000` runs more of them than the tests do. After that, `python3 tests/suites/collections/compare.py 2000 1 native` compares other scripts with Python.

`web/forms.rs` has cases of our own for forms with files (RFC 7578) and cookies (RFC 6265).

The Autobahn test suite for web sockets is a program for Python 2, which its makers give as an image for Docker. `just autobahn` runs it in a container without a network. `web/sockets.rs` has frames of our own for the same rules, which run with all tests.

h2spec 2.6.0 (github.com/summerwind/h2spec, MIT) is a program and not a list of cases, so it is not in the repository: `just h2spec` loads it, checks its digest, and runs it. Its three cases that depend on who is faster are named in `web/http2.rs`.

To take a new version, copy the same files, write `SHA256SUMS` again with the new address and version in its first lines, and run the tests.

## Comparing with another program
`compare.py` makes values by chance with a seed, and shows the smallest ones that our library and PyYAML, `tomllib`, or `csv` of Python see differently: `python3 tests/suites/compare.py yaml 2000 1`, after the tests of the suite ran once. `compare.py store` wrote `yaml/python.json`, which the tests read, so that they need no Python.

`just chance` runs the programs in `chance/`, which need more time than a test has, with a seed. Each prints what differs, and fails then. `races.py`, `tasks.py`, and `mutants.py` run programs that can ask for any amount of memory, so `memory.py` lets each of the three and all that it starts use 8 GiB together. It limits memory and not addresses, as the allocator of a native program reserves 64 GiB of those. They run every night with another seed:

| Program | What it compares |
|---|---|
| `both.py` | Every function of the library that needs nothing outside, called with values by chance: the native target with Node. It reads the functions from `docs/4-library.md`, so a new one takes part by itself |
| `every.py` | The same functions, and those with an effect that a test can handle, with the values at the edges of each type: an empty text, a zero character, `NaN`, the largest number. A panic needs a word in the comment of the function |
| `states.py` | Programs that change arrays, records, maps, and texts, with a reader of them in Python whose values never change. This is the one that sees a mistake in what both targets share. `just states 7 100000` runs many more, of which each night has its part |
| `model.py` | Dates, weeks, patterns, local times around the changes of clocks, paths, ranges, and streams with Python |
| `written.py` | YAML, TOML, CSV, and JSON that the library writes with what Ruby and Python read |
| `urls.py` | URLs, links on a page, and queries with those that Node reads as browsers do |
| `templates.py` | Hostile values in templates of HTML, read by the parser of Python: a value stays a text or the value of its attribute |
| `files.py` | Files on the disk with those of `files.in_memory`, step by step, with links, open files, and failures |
| `requests.py` | Requests to a server on this machine with those that `http.answered` and `http.answer` answer in a test |
| `connections.py` | A connection of this machine with one of `tcp.answered`, step by step |
| `long.py` | Functions of 10,000 and 100,000 lines: the time of the compiler grows with the lines and not with their square, and the programs do what they say. `just long` runs it, each night |
| `races.py` | Programs in which tasks, handlers, and the code around them use the same variables, with what the compiler has to say to each: it refuses those with a race, and takes the others, which run with the right result |
| `tasks.py` | Trees of functions with handlers, scopes, and tasks that end in every way, with what they have to print: with their value, with nobody who waits, cancelled, or stopped by a failure, and in deferred code that waits. The objects are checked |
| `editor.py` | A file after hundreds of changes in an editor with the same text opened anew, for all that the language server says |
| `renamed.py` | A program before and after something in it got another name in an editor |
| `fixed.py` | Programs with a mistake, and what an editor offers for it: afterwards an error is gone, and nothing new is written wrong |
| `shaken.py` | Files of this repository that are changed by chance and then formatted: twice gives the same, and no word and no comment is lost |
| `mutants.py` | Programs of the tests that are changed by chance: the compiler never fails itself, and both targets say the same |

## Cases of our own
Where a suite has gaps, the test in Rust adds cases: scalars of YAML and what has to be in quotes, `null` in TOML, numbers of JSON that are read into a type, and values by chance that `serde_json` reads again. `csv/rules.json` has the rules of RFC 4180, each with its number. `text/times.rs` has moments that RFC 3339 allows and refuses, and compares dates by chance with a calendar of our own. The zones of a page are those of the browser and are not tested here: of the 883 cases, 33 have another answer in Node 26, nearly all before 1970. The examples of RFC 4648 are in `bytes/encodings.rs`. Numbers by chance are printed and compared with what the standard library of Rust prints. `arithmetic` has no files of others: `text/arithmetic.rs` compares every operation with what Rust calculates, for all pairs of the numbers at the edges of each type.
