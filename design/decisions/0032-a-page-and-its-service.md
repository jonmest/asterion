# 0032 — A Page and its Service

**Date:** 2026-12-22

**Status:** Accepted.

## Context
A page and the service that it talks to share their types and their calls, but not how they are started. `asterion dev` built and served the page, and passed requests on to a server that `--api` named. The service was built and started by hand, again after each change, and putting both on a server was a list of files to copy.

## Choice
A workspace can be an **app** (`[PKG-30]`): `[app]` in its `asterion.toml` names the package that is the page and the package that is the service. `asterion dev` and `asterion build` for the workspace then handle both.

- **A workspace, and not one package with two programs.** A package has one `main` and one list of dependencies and trusted foreign code. A page needs the foreign code of `ui`, and its service should not get it. The shared API is a package of its own already, so that both see only what is meant for both.
- **Nothing is known by a name.** The service learns its address and the folder of the page through two variables of the environment, whose names are in `[app]`. So the same program runs under `asterion dev`, from the built folder, and in any other place that can set a variable.
- **The service sends the files of the page itself**, with its own code. A server for files in the standard library would decide about caches, types, and the first page (`[PRG-21]`), and those are choices of the app.
- **Two builds, each with its own watch.** A change of the page leaves the service and its open connections alone. A service that does not build leaves the last good one running.
- **Requests that go on to the service are passed part by part**, in the turns of the one thread of `asterion dev`, because a stream of changes never ends. Before, an answer was read whole, so `--api` could not carry a stream.

### How the service ends with `asterion dev`
Ctrl-C reaches `asterion dev`, but a crash or `SIGKILL` gives it no moment to end anything. So it starts `asterion` once more, with a hidden command, as the parent of the service. That process waits at the end of a pipe that `asterion dev` holds. The system closes the pipe when `asterion dev` is gone, for whatever reason, and the service gets `SIGTERM`, and `SIGKILL` after five seconds. This needs no code that is specific to Linux.

Sending a signal and waiting at a pipe with a time limit are not in the standard library of Rust. They come from **`rustix`** 1.1.6, which has them without `unsafe`, and which was in `Cargo.lock` already, for `tempfile`.

## What was not chosen
- **A signal at the death of the parent** (`prctl` on Linux): it needs `unsafe` code between `fork` and `exec`, and no other system has it.
- **The page inside of the executable of the service**: one file less to copy, but the service would need a way to read what is inside of it, on both targets.

## Reconsider if
- Many services write the same code for the files of a page: then it belongs in a library.
- An app needs more than one service: then `service` becomes a list, and each needs its own variables and the paths that go to it.
