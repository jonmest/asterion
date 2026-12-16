# 0006 — A Smaller Core

**Date:** 2026-12-16

## Context
The design had grown to 349 rules before the first program ran. They included a package manager, remote calls, a debugger, and two kinds of output. That was more than anyone could follow. This record defines a smaller core and lists what was removed from it.

## Moved to `later/`
These ideas are kept word for word, but are not part of the language now. Each file says when to come back to it.

| What | File | Why |
|---|---|---|
| `unique` | `unique.md` | Our most complicated rules. None of the examples needed it |
| Tasks, and saving `resume` | `tasks.md` | Needs basic effects first |
| Remote calls | `remote-calls.md` | Mostly belongs in a library. The file says how to make it smaller |
| Packages, tools | `packages.md`, `tools.md` | Nothing to package or debug yet |
| JavaScript and machine code, calling C and JS | `backends.md`, `foreign-code.md` | An interpreter is enough to judge the language. *Changed by `0010-javascript-first.md`: there is no interpreter, and JavaScript comes first* |
| JSON, property tests, hash collections | `data-formats.md`, `testing.md`, `collections.md` | Can be added without changing anything else |

## Changed
- `resume` cannot leave its handler clause (`[EFF-14]`). It could before, for tasks.
- `local` and `once` are explained in plain words. The rules are the same without `unique`.
- The chapter about the compiler contains only what users can rely on. How it works is in `docs/2-compiler.md`.

## Deleted
Everything is in the history of the repository, up to commit `a52b66f`.

| What | Why |
|---|---|
| Six engineering documents | Now one page, `engineering.md`, with the rules that are really used |
| The plan with eleven milestones, and the list of which rule belongs to which | It planned years ahead of a language that nobody had tried. Now `plan.md` |
| Old reviews and proposals | Their results are in the specification |
| Two checks for parts of the compiler that do not exist, and the entries of nine such crates in `layers.toml` | They checked nothing |
| `unboxed` in the parser | It was accepted and then ignored. The word stays reserved |

## Kept on Purpose
- **`|>`**.
- **The compiler code.** Every function in it is used. For the ideas in `later/`, it only reads a few words, such as `unique`, and says that they are not supported.
- **All checks of the code.**

## Reconsider if
A program in the core language needs something from `later/`. Then that one thing comes back.
