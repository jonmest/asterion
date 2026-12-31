# 0111 — A Website With the Compiler

**Date:** 2026-12-30

**Status:** Proposed. The owner asked for the website and has seen it. The new crate has to be approved.

## Context
Asterion had no website. Whoever heard of it had only the repository, and had to build the compiler to try one line. The website is one page that says what the language is, with a tour of sixteen programs that a reader can change and run.

A program that somebody changed has to be compiled, and the messages of the compiler are a large part of what the tour shows.

## Choice
**The compiler runs in the page.** `website/engine` is a crate, `asterion-website-engine`, that gives the compiler a text and gets JavaScript or messages back. It is built for `wasm32-unknown-unknown`. So the tour shows what the compiler really says, also about programs that nobody thought of, and the website is only files, which any web server can deliver.

**The crate is a workspace of its own,** with its own `Cargo.lock`. No crate of the compiler depends on it, so `compiler/layers.toml` stays as it is. It uses `asterion-compile`, `asterion-diag`, `asterion-js`, and `asterion-render`, and from outside only `serde_json`, which the compiler has already.

**The build runs every program.** `website/build.mjs` compiles and runs each program of the tour and each change that the page suggests, and compares what they write. It tests the service at the top of the page, runs the command, and looks up every link into `docs/`. If something differs, there is no website. The page has no other dependencies, and needs only Node to be built.

**GitHub publishes it.** The workflow `website` builds the website for each pull request, and brings it to GitHub Pages from `main`. If a program of the tour does something else than the page says, nothing is published, and the website stays as it was.

## What we did not choose
- **A server that compiles.** It would run programs of strangers, cost money, and could be down.
- **Fixed answers for fixed changes.** They become wrong when the compiler changes, and a reader could not try something else.
- **Building it by hand,** and a branch with the finished files. Somebody would have to think of it after every change of the language.
- **A crate in the workspace of the compiler.** Then `just check` would build it, but every build of the compiler would know the website.

## Costs
- **Size:** The compiler is 6.7 MB, or 2.2 MB compressed with gzip. The page loads it only when somebody first touches a program.
- `just check` does not build the website, because that takes the installed `asterion`. The workflow does. So whoever breaks the tour hears it on GitHub, and `just website` says it before.
- `website/engine/Cargo.lock` is a second list of the same dependencies. If a crate of the compiler that the page needs gets another one, the build says that this list has to change as well.
- The tour needs `asterion-js`. Without the target for browsers, the programs could not run in the page.
