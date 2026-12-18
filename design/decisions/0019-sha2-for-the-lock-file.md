# 0019 — `sha2` Calculates the Hashes in `asterion.lock`

**Date:** 2026-12-18

## Context
`asterion.lock` records a content hash of every package from Git, and a package whose content does not match is rejected (`[PKG-08]`). A package is fetched with the installed program `git`, into a folder of the user that every program shares. Each commit has a folder of its own there, so programs that need different commits of a package do not disturb each other.

The ID of a Git commit is already a hash, but it is not enough:
- It is SHA-1 in almost every repository, and two different contents with the same SHA-1 have been made on purpose.
- It covers the history, not the files in the folder. It does not notice a file that was changed after it was fetched.

## Choice
`asterion-cli` uses the crate `sha2` for SHA-256, without its optional features.

- The hash covers every file of the commit: the path, the length, and the content of each, in the order of the paths. Paths are written with `/`, so the hash is the same on every system.
- Only `asterion-cli` calculates hashes. The compiler crates know nothing about them.

## What we did not choose
- **SHA-256 written by hand.** It is about a hundred lines, and the official examples would test it. But it is code about security that we would have to keep right ourselves, where a crate that many people read already exists.
- **Calling `sha256sum` or `git hash-object`.** One process per file is slow, `sha256sum` is not installed everywhere, and `git hash-object` gives SHA-1.
- **A Git library instead of the program `git`.** It is dozens of crates, and it would not use the logins that people have already set up for `git`.
- **BLAKE3.** It is faster, but the speed does not matter for a few source files, and SHA-256 is what other tools can check.

## Costs
- Seven more crates from outside are compiled: `sha2` and what it needs. The limit for them goes from 54 to 61.
- Fetching needs the program `git` to be installed.

## Reconsider if
- A registry is built. Its packages would not come through Git, and the hash should then be the one that the registry uses.
