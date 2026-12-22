# 00 — How to Read This

These chapters say exactly what the language does. For an introduction, read `docs/1-language.md` instead.

- **SHALL** and **SHALL NOT** mark requirements, and **MAY** marks something allowed.
- Every rule has an ID such as `[EFF-30]`, which never changes. Gaps in the numbers are rules that were moved to `../later/` or withdrawn.
- If two rules disagree, that is a mistake in this specification.
- If an example and a rule disagree, the rule is right.
- Code marked `ml` is Asterion code. Function signatures without a body describe library functions.

| Chapter | IDs | Content |
|---|---|---|
| `01-lexical.md` | LEX | Characters and tokens |
| `02-modules.md` | MOD | Files, imports, visibility, opaque types, tests |
| `03-types.md` | TYP | Types, traits, numbers, text |
| `04-effects.md` | EFF | Effects, handlers, failure |
| `05-modes.md` | MODE | `local` |
| `06-expressions.md` | EXP | Evaluation, patterns, calls, `defer` |
| `07-ffi.md` | FFI | Calling foreign code |
| `08-compiler.md` | ARC | What the compiler promises |
| `09-grammar.md` | GRM | Syntax |
| `10-programs.md` | PRG | `main`, exit, system effects |
| `11-packages.md` | PKG | Packages and their dependencies |
| `12-tools.md` | CMD | Commands for everyday work |

Words such as *handler* and *row* are explained in `docs/3-words.md`.
