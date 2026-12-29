# 0040 — Releases That Need No Rust

**Date:** 2026-12-22

## Context
`just install` builds Asterion from its source. That needs the Rust compiler, the source, and many minutes. Somebody who only wants to write a program in Asterion should need none of them.

## Choice
1. **One archive for each machine**, `asterion-linux-x64.tar.gz` and `asterion-linux-arm64.tar.gz`. Each has `asterion`, `ast`, and the start programs for both machines, so `build --target` works for the other one at once. The version is not in the name, so `releases/latest/download/` always finds the newest.
2. **`asterion` is linked with musl**, as the start programs are, so it runs on every Linux, also in a container with nothing else in it.
3. **Each start program is built once** and is in both archives. If each archive had its own, `asterion build` would write different files on the two machines.
4. **`clang` and `rust-lld` build everything**, on both kinds of machine and for both. The compiler itself has no C in it, and `ring` in the start programs has.
5. **`install.sh` is one short file** for `sh`. It takes `curl` or `wget`, because a fresh Debian or Ubuntu has only the second and Alpine too. It checks the archive against `SHA256SUMS`, does its work inside the folder that it installs to, and moves each finished file to its place in one step. It changes no settings of the shell, but says what to write into them.
6. **GitHub builds, and a person publishes.** A tag `v0.1.0` starts it, and has to be the version in `compiler/Cargo.toml`. The job that can write to the repository runs only actions of GitHub. It attests where each file came from, so nobody has to trust the checksums alone, which lie beside the archives.
7. **No code from npm runs where the programs are.** `vsce`, which packs the extension for VS Code, brings about 130 packages of many people. Each of them could change a program before its checksum is made, and the attestation would vouch for it. So a job of its own packs the extension, and gives only that file on. The versions are those in `editors/pack/package-lock.json`. The extension is an ordinary file of the release, and is in no marketplace. It looks for `asterion` also where `install.sh` puts it, because an editor that was started from a menu often does not have that folder in its PATH.
8. **`asterion --version` says the commit and its date**, in every way of building it, also with `cargo build` and `cargo install`: `build.rs` of `asterion-cli` asks Git, and `-changed` comes after the commit if files differ from it. This compiles the last crate again after a commit, which takes seconds. Without it, an `asterion` that somebody built without `just` could not say what it is, which happened. The recipes pass nothing in.
9. **`asterion.cdx.json` lists what is inside**, the packages and the C libraries with their versions and licenses, in the form CycloneDX. Programs that look for known problems read it. `cargo xtask parts` writes it from what `LICENSES.txt` is made of, so it needs no tool.
10. **A release is tried every night.** `nightly.yml` makes all files with `just dist` on one machine and installs them, because an error in a recipe that nobody runs was found only by a rehearsal.

## The licenses of others
`cargo xtask licenses` writes `LICENSES.txt` from what Cargo knows about the packages, and fails if one comes without a text. A test does the same, so it is found before a release. A package can have code of others in a folder of its own, as `ring` has, so the texts there count too. We wrote it ourselves because `cargo-about` would be one more tool to install, with a list of exceptions of its own, and does not know musl. The licenses of the standard library of Rust come with Rust, as `LICENSES-RUST.html`.

The packages inside have these licenses: MIT, Apache-2.0, Apache-2.0 with the exception of LLVM, BSD-3-Clause, ISC, Zlib, and Unicode-3.0. Where an author offers a choice with 0BSD, BSL-1.0, or the Unlicense, one of the others is in it too. All of them allow what we do, as long as their texts come along. `cargo deny` now also checks the packages of the runtime library.

An executable that `asterion build` makes contains a start program, so whoever gives it to others has to give them `LICENSES.txt` and `LICENSES-RUST.html` as well.

Asterion itself is under MIT or Apache-2.0, as whoever uses it chooses, and both texts are in the archive.

## Building again
The archives have no time but that of the commit, no owner, and no path of the machine. Building a commit twice, in two folders and with two folders of Cargo, gives the same files, byte for byte. That needed three things:

- Cargo names a crate outside of a workspace by its full path, and the order of the functions follows from the names. `asterion-abi` belongs to the workspace of the compiler, so the runtime library reaches it through a link in its own folder `crates`.
- OpenSSL writes the time and the path of its compiler into the program. `with-musl.sh` gives it always the same.
- `just dist-archives` ends with an error if a program names the folder that it was built in.
- Another version of `clang` or `gzip` can make other files. The version of Rust is fixed.

## Tools
| Tool | Version | For |
|---|---|---|
| `@vscode/vsce` | 4.1.1 | Packs the extension for VS Code, with the packages that `editors/pack/package-lock.json` names |
| `actions/checkout`, `cache`, `setup-node`, `upload-artifact`, `download-artifact`, `attest-build-provenance` | By commit | The workflows |

No package is new in `asterion` or the start programs.

## What we did not choose
- **Packages for `apt`, `brew`, or npm.** Each is a place of its own to keep up to date. The archives are what they would be made of.
- **An `asterion update` command.** Running `install.sh` again does it.
- **Signatures with a key of our own.** Somebody would have to keep the key safe. The attestation needs none.
- **Writing to `~/.profile`.** People set up their shells in different ways, and a script that changes such files is hard to undo.

## Reconsider if
- `asterion` is slow because of the allocator of musl. It was not measured.
- Asterion runs on macOS or Windows.
