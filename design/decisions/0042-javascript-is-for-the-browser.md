# 0042 — JavaScript is for the Browser

**Date:** 2026-12-22

**Status:** Accepted. It ends what `0010-javascript-first.md` and `0027-the-native-target.md` say about Node as a place for services.

## Context
JavaScript came first, and Node ran services until there was machine code. Now there is, with everything that a service needs. Files, connections, web servers, keys for TLS, and passwords existed twice: in the runtime library in Rust, and in about 1,900 lines of the JavaScript runtime that only Node could use. Each new part of the library had to be written and compared twice, and nobody gained a program from the second one.

Nothing said which part of the library works where, either. A page that read a file was built, and failed when someone opened it.

## Choice
**JavaScript is for the browser, and machine code is for everything else.**

- **A package says what it is for** (`[PKG-03]`): `targets = ["native"]`, `["browser"]`, or both. Without the key, a program is for `native`, and a library is for both. So the many small examples and single files need no key, and a page needs one line.
- **One table says what each target has.** It is in `[PKG-03]`. `cargo xtask codegen` makes from it what the compiler checks and what `docs/4-library.md` says about each module.
- **What a target does not have is an error where it is written**: at the import, at the name of an effect, or at the foreign function, and in the editor too. It does not matter whether a program reaches it. A handler of a test does not change this: code that needs `Files` is code for services.
- **`browser_modules` names the part of a package for both that only the browser has.** `ui` has components that a service writes as HTML and a page shows, and only `ui/screen` and `ui/browser` need the browser. The examples `notes_api` and `exchange` use the components of their pages natively.
- **`asterion run`, `build`, and `test` choose the target from this**, and `--target` can say another one.
- **`asterion test` for a library that is for both runs its tests as machine code.** Both targets are checked each time, and the comparison of the two is the work of the tests of Asterion, not of every user. Whoever wants to run a library as JavaScript as well uses `--target browser`.
- **Node is a tool for tests.** It runs the JavaScript of tests, and of `asterion run --target browser`, so only those who write pages need it.
- **The native program is run from memory** by `asterion run` and `asterion test`, and `asterion` becomes that program. Before, a signal ended `asterion` and left the program and its file in the folder for temporary files behind.

## What was not chosen
- **The targets of a module follow from what it imports.** Then nobody would write anything. But a new import in a shared library would silently take the page away from it, and the error would be in another package.
- **A library in two packages**, one for both and one for the browser. That is possible, and needs nothing from the compiler. But each page whose components a service also uses would become three packages.
- **Errors only for what a program reaches**, as for `[trust]`. A library would then be found wrong by those who use it, and not by those who write it.
- **Two words for the target of pages**, `browser` in `asterion.toml` and `javascript` for `--target`.

## Costs
- The servers and the files of the native target are no longer compared with a second program. The answers that Node gave are written down in the tests instead.
- Whoever has no Linux cannot run services on their own system. `asterion build --target linux-x64` writes one for a machine or a container that can.
- `std/crypto` has bytes as text, which a page can use, next to what only a native program has. A row of the table is about a whole module, so these functions are in `std/crypto/encoding` as well.
- `HttpParts.send` worked in Node and is native only now: a browser cannot promise to send a body in parts.

## Reconsider if
- A platform for services runs only JavaScript, and someone needs Asterion there.
- Programs in the browser can do what the table gives only to native ones, such as making digests. Then the row goes.
