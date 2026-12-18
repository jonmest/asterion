# 0020 — The Library Is Asterion on Top, and Borrowed Code Below

**Date:** 2026-12-18

## Context
The standard library is written in Asterion, on a few functions that the target has itself. That keeps one meaning on every target, but it has two costs:

- **Speed.** Searching and splitting text goes through an array of characters and builds the result one character at a time. Changing one element of an array copies the array.
- **Work that should not be ours.** TLS, HTTP/2, QUIC, compression, and printing a floating-point number exactly are large and easy to get wrong. Others have written them and tested them in use for years.

A program has to do the same on every target (`[ARC-18]`). Code in Asterion gives that for nothing. Borrowed code does not: behind each target is a different library, and they differ in small things, such as the order of a map, what counts as a space, or how a number is printed.

## Choice
The part of the library that programs see is Asterion. The work below it is borrowed wherever something well tested exists.

1. **The specification says what a function does.** Not "what JavaScript does": the rule names the result, also at the edges.
2. **Each target implements it with the best that it has.** On the two JavaScript targets that is what the browser or Node offers, and nothing else: a compiled program is files that run as they are, without packages from npm. On machine code it is Rust libraries in the runtime library that is linked to every program.
3. **The same conformance tests run on every target.** A function that is borrowed has a test for its edges, because that is where the libraries differ.
4. **Where the meaning cannot be fixed, the code stays ours.** `Map` compares keys with `Eq` and `Ord` of Asterion, which no map of a target does for records.
5. **A borrowed function is a built-in function of the target.** The library reaches it through `extern "intrinsic"`, as it does for the length of an array. Programs do not see the difference.

On machine code, each Rust library still needs its own record here, with a fixed version.

### What is built on what
"Asterion" means written in Asterion on other parts of the library. The column for machine code is the plan: that target does not exist yet.

| Part of the library | JavaScript | Machine code | What the specification has to fix |
|---|---|---|---|
| `Option`, `Result`, `List`, `Iter`, the traits | Asterion | Asterion | They are the language |
| Text: searching, splitting, replacing, joining | The target | The target | Text is a row of Unicode scalar values. What `trim` removes. An empty separator |
| Text of numbers, and reading numbers | The target | A library | The shortest text that gives the same number (`[TYP-50]`, `[TYP-53]`) |
| Arrays: length, element, change | The target | The runtime | A change that nobody can see may happen in place (`[EXP-07]`) |
| Sorting | The target | A library | Equal elements keep their order |
| `Map`, `Set` | Asterion. The table inside can be the target's later | The same | The order of the elements |
| `Decimal` | Asterion | Asterion, or a library | Already fixed (`[TYP-54]`, `[TYP-55]`) |
| JSON: the traits and the values | Asterion | Asterion | Already fixed (`[TYP-56]`) |
| JSON: reading the text | Asterion. The target's reader rounds large numbers | A library | Numbers that `f64` cannot hold |
| `Console`, `Env`, `Files`, `Clock` | The target | The operating system | The kinds of failure |
| `Random` | The target | The operating system | Nothing about the numbers themselves |
| Tasks and waiting (`Async`, not built) | The target's own loop | Tokio. Scopes, cancelling, and `defer` are a thin part of ours on top | What a task is (`later/tasks.md`) |
| `Http` client (not built) | `fetch` | Libraries | The operations. Not the version of HTTP, which the target chooses |
| `Http` server | Node (`node:http`) | Libraries | The operations and answers. Bodies are whole, at most 16 MB, or in parts (`PRG-19`). Connections that stay open are the platform's |
| `Net`, TLS (not built) | Node. Not in the browser | Libraries | The kinds of failure. Certificates are always checked |
| Compression, cryptography (not built) | The target | Libraries | The formats |

## What we did not choose
- **Everything in Asterion.** One meaning without effort, and nothing from outside to trust. But text and arrays stay slow, and we would write TLS ourselves, which nobody should.
- **Packages from npm for the JavaScript targets.** More would be ready to use, such as a decimal type. But a compiled program would need them installed, and would no longer run in a browser from its own files.
- **Our own scheduler for tasks on machine code.** It would do exactly what the language says. Tokio already watches sockets and timers on every common system and spreads work over cores, and years of use have found its mistakes. The rules of the language need only a thin part on top of it.
- **Libraries that only speak a protocol and leave the waiting to us.** They would work with any scheduler, also on a system that Tokio does not know. With Tokio below, the libraries that most Rust services use fit as they are, and they are better tested.

## Costs
- A function exists once per target. A mistake can be on one target only, and only the conformance tests find it.
- Borrowed code on machine code is in every program that uses it. It is linked only when the effect that needs it is used.
- The hash of the library in `dist/build.json` (`[PKG-19]`) has to cover the borrowed parts, or the same input no longer means the same output.
- A new target has more functions to bring.

## Reconsider if
- A target comes without an operating system that Tokio knows, such as a small kernel of our own. Tasks then need another engine there, so the part of ours on top of Tokio stays small and does not show Tokio to the rest of the runtime.
- Two targets cannot be made to agree on a function. It then goes back to Asterion.
