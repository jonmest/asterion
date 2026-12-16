# Decisions Made Overnight, 2026-12-16

Choices made without asking, while closing the gaps in the specification. All of them can still be changed cheaply. The first table lists the ones that everyday code will notice.

**Confirmed by Jon on 2026-12-16:** 1, 2, 3, and 6. `HashMap` and `HashSet` were added for speed (`[TYP-51]`).
**Changed:** 8. Incompatible versions may exist side by side if no package can see both (`[PKG-07]`).

## Please check these
| # | Decision | Example | Main alternative | Rule |
|---|---|---|---|---|
| 1 | Integer overflow stops the program, in every build | `i32` maximum + 1 panics | Wrap around silently, as in C or Java | `[TYP-43]` |
| 2 | `?` always raises a `Fail`, also in functions that return `Result` | `let x = parse(text)?` needs `/ {Fail[ParseError]}` | Return early, as in Rust; two meanings | `[EFF-18]` |
| 3 | Ignoring a result is an error | `send(message)` alone does not compile if it returns a `Result`; write `let _ =` | A warning | `[EXP-45]` |
| 4 | `NaN` equals itself and sorts last | `x == x` is always true | The usual floating-point rule | `[TYP-47]` |
| 5 | No default arguments and no overloading | Every parameter is always given | Allow defaults | `[EXP-08]` |
| 6 | `Map` and `Set` are sorted by key | The same order on every run | Hash maps, faster but with random order | `[TYP-30]` |
| 7 | `String` has no `len()` | `byte_len()` or `chars()` | Pick one meaning | `[TYP-49]` |
| 8 | A program contains one version of each package | Conflicts fail the build with an explanation | Allow several, as npm does | `[PKG-07]` |
| 9 | Dependencies that call foreign code must be listed by the program | `[trust] foreign = ["kafka"]` | Trust all dependencies | `[PKG-11]` |

## Problems found by writing the example programs
| Problem | Fix | Rule |
|---|---|---|
| A failed query would have ended the whole server | Operations can declare `Fail`, so the caller handles it | `[EFF-44]` |
| `list.fold(...)` with a callback did not type-check | `local` in callbacks only applies when the list is `local` | `[MODE-40]` |
| A guard that failed could use up a `once` value | Values are taken out only when the arm is chosen | `[MODE-37]` |
| Inside its module, an opaque type could not be told apart from the wrapped type | `Email(text)` creates it, and a pattern opens it | `[MOD-15]` |
| Reading part of a borrowed `unique` value locked all of it | Elements are separate from their container | `[MODE-34]` |
| Testing a command required its effects | Commands use ordinary functions, not `once` | `[EFF-28]` |
| Background tasks broke the rule against ignored results | `start` for tasks without a result | `[EFF-21]` |

## Other gaps closed
- **Numbers:** division, conversions, bit operations; `usize` holds 0 to 2^53 - 1 everywhere, so it is exact on JS (`[TYP-44]`–`[TYP-48]`).
- **JSON:** the exact format of every type (`[TYP-26]`).
- **Effects:** names for sets of effects, rows as type parameters, what a handler must contain (`[EFF-37]`–`[EFF-39]`).
- **Tasks:** channels, replies, timers, deadlocks (`[EFF-23]`, `[EFF-41]`–`[EFF-43]`).
- **Names:** lookup order, how variants are written (`[MOD-24]`, `[TYP-40]`).
- **JS and C:** your two agreed fixes, the full type table, and `/ {}` as the only way to claim that foreign code is pure (`[FFI-03]`, `[FFI-11]`, `[FFI-23]`, `[FFI-24]`).
- **New chapters:** conventions (`00`) and packages with layers (`12`). Property tests and files per platform are in `02`.
- **Syntax:** `if let`.

## Architecture
| Decision | Why | Rule |
|---|---|---|
| MIR keeps `if` and loops instead of jumps | The JS backend would otherwise have to reconstruct them | `[ARC-11]` |
| A small interpreter defines correct behavior | The Lean model cannot be run yet, so the promised comparison was not possible | `[ARC-18]` |
| Modes are checked on Core, in their own crate | Fewer constructs to handle, and the same checker can verify later passes | `[ARC-27]` |
| LLVM is used through `clang` and text files | No `unsafe` code and no linking with LLVM in the compiler | `[ARC-15]` |
| A map type that cannot be iterated replaces a lint | The planned lint cannot work: ast-grep does not know the types of variables | `[STD-10]` |

## Still open
- **Not proved:** the Lean model was not changed tonight. `formal/README.md` lists what it lacks. The rules with the most risk are `[EFF-30]`, `[EFF-33]`, and `[MODE-33]`–`[MODE-40]`.
- **Checked by hand only:** the example programs parse, but their types and modes were checked by reading.
- **Known inconvenience:** a type from one package cannot implement a trait from another in a third package (`[TYP-21]`). The shop therefore writes `${id.display()}` in SQL.
- **Not designed:** the package registry, waiting on several channels at once, and crash-proof workflows.
- **Names of standard library functions** in the examples are suggestions.
