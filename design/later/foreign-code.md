# Calling C and JavaScript

**What:** What may be passed to foreign code, and how it is checked.

**Why later:** It depends on `backends.md`.

**Come back when:** A program needs more than `../spec/07-ffi.md` has. Step 6 of `plan.md` started with that part.

## Rules
- `[FFI-22]` gives the effects that an `extern` declaration may name: `IO`, `Async`, and those of the functions it passes to foreign code. The rules below would also allow `Fail` (`[FFI-07]`) in the effect row.
- **[FFI-05]** Raw `null` and `undefined` (JS) or null pointers (C) SHALL NOT enter Asterion value space untyped.
- **[FFI-06]** On the JS target, an `extern "js"` return type of `Option[T]` SHALL automatically map JS `null` and `undefined` to `None`, and any other value to `Some(v)`.
- **[FFI-07]** On the JS target, an `extern "js"` function returning `Result[T, JsError]` (or declaring `does Fail[JsError]`) SHALL turn thrown exceptions and rejected promises into `Err(JsError)` or `Fail.raise(JsError)`.
- **[FFI-08]** An exception from an `extern "js"` function that did NOT declare `Result` or `Fail` is a `panic`. A rejected promise is an exception that nobody catches (`[FFI-12]`).
- A mismatch per `[FFI-23]` is a panic, as that rule says. The idea of `JsValue` (`[FFI-13]`) is that its values are not checked until they are decoded.
- **[FFI-24]** **C calls that may block:** Calls to `extern "c"` functions with a non-empty effect row SHALL NOT hold up other tasks; the runtime moves them to separate threads. Pure ones run directly. Consecutive calls may run on different threads, so libraries that require one fixed thread are not supported in v1.
- **[FFI-09]** On the native C target, nullable C pointers SHALL be typed as `Option[Ptr[T]]` (mapping `NULL` to `None`, non-null to `Some(ptr)` with null-pointer optimization).
- **[FFI-10]** Each Asterion module compiled to the JS target SHALL emit a standard ES module (`.js`) alongside a matching TypeScript declaration file (`.d.ts`) and source map (`.js.map`).
- **[FFI-11]** Exported (`pub`) Asterion types map to TypeScript as follows; `[FFI-23]` gives their JS values:

  | Asterion | TypeScript |
  |---|---|
  | `i8`–`i32`, `u8`–`u32`, `usize`, `f32`, `f64` | `number` |
  | `i64`, `u64` | `bigint` |
  | `Bool`, `String`, `Char`, `Unit` | `boolean`, `string`, `string`, `undefined` |
  | Record | Object with `readonly` fields |
  | Variant with labeled fields | `{ readonly tag: "Placed", readonly id: number }` |
  | Variant with positional fields | `{ readonly tag: "Paid", readonly _0: number }` |
  | Tuple, `Array[T]` | `readonly` tuple, `readonly T[]` |
  | Opaque type | Branded type |
  | Pure function | Function |
  | Function with system effects | Function returning a `Promise` |
  | Function with `Fail[X]` | As above, but throws or rejects with an `AsterionError` that holds the `X` |
  | `List`, `Map`, `Set` | Opaque types with conversion functions |

  `Result` follows the rule for variants. `Option[T]` maps to `T` or `null` (or `undefined` from JS), as `[FFI-23]` says. A function with any other effect, or with `unique`, `local`, or `once` parameters, is not exported to JS.
- Today foreign code is not told when the task that waits for its promise is cancelled (`[FFI-12]`). A foreign function that waits MAY get an `AbortSignal` as its last parameter, which is aborted then, so that it can stop what it does.
- **[FFI-13]** An opaque `JsValue` type is provided in the JS target standard library for passing untyped foreign handles (e.g., DOM nodes, third-party library instances) safely across `extern "js"` boundaries without exposing raw JS semantics to Asterion code.
- **[FFI-14]** On native targets, `extern "c"` functions follow the platform C ABI (`cdecl` / System V / Win64).
- **[FFI-15]** Only C-ABI-compatible types MAY cross an `extern "c"` boundary: fixed-width numeric primitives, `Bool`, `Ptr[T]`, `Option[Ptr[T]]`, `CStr`, function pointers, and `unboxed` records whose fields are C-ABI-compatible.
- **[FFI-16]** Asterion `String` values are UTF-8 and NOT null-terminated; passing strings to C requires explicit conversion to `CStr` (null-terminated) or passing `(Ptr[u8], usize)`.
- **[FFI-17]** Native FFI calls SHALL NOT invoke Asterion effect operations or suspend across C stack frames; callbacks passed to C SHALL be pure (or handle all effects internally).
- **[FFI-18]** A `local` value or `Slice[T]` passed to an `extern` function SHALL NOT be retained by the foreign code after the call returns.
- **[FFI-19]** Foreign resources requiring explicit cleanup (e.g., file descriptors, database handles, manual allocations) SHOULD be wrapped in an opaque type per `[MOD-13]` and exposed through a scoped helper per `[MODE-25]`.
- **[FFI-20]** `extern "c"` blocks are compiled only on native targets; `extern "js"` blocks are compiled only on the JS target. "The JS target" covers both browsers and server-side JS such as Node.
- **[FFI-21]** `extern` declarations SHOULD be kept in dedicated adapter modules, with one file per platform (`[MOD-26]`). A package can enforce this with layers (`[PKG-09]`).

## Building C
A plan for the native target. Nothing of it is decided.

**The problem:** `[PKG-10]` says that building a package runs no code from it, so there are no build scripts. On JS that costs nothing, because foreign code is a file that is copied. A package that wraps a C library needs someone to compile the C. Other languages leave that to a build script, which can do anything on the machine of whoever builds.

**The plan:** A package says which C files it has, and the Asterion compiler compiles them itself.

- **[FFI-25]** **C files of a package:** `extern "c" from "./sqlite/sqlite3.c"` names a C file in the folder of the Asterion module, or further inside, as `extern "js"` names a JavaScript file (`[FFI-01]`). The compiler compiles every named file with the `clang` that it already runs at a fixed version (`[ARC-15]`), and puts the result into the program. The package MAY set two things, and nothing else:
  ```toml
  [c]
  include = ["sqlite"]                          # folders of the package with header files
  define = { SQLITE_OMIT_LOAD_EXTENSION = "1" } # names that the C code can ask for
  ```
  There are no other options, no commands, and no scripts. Header files are found only in the package and in the C library that comes with the compiler, never on the machine. So a build runs nothing from the package (`[PKG-10]`), gives the same bytes everywhere (`[ARC-25]`), and can build for another kind of machine without preparation.
- **[FFI-26]** **Libraries of the machine:** `extern "c"` without `from` calls a library that is not in any package, such as the one of the operating system. The package names it under `[c] system = ["ssl"]`. Such a program depends on what is installed where it runs, so `[ARC-25]` holds only for its own files. The program that is built SHALL allow each such library under `[trust] system = [...]`, and `build.json` lists them (`[PKG-19]`). A program without them needs nothing from the machine, and can run in a container that holds nothing else.
- The C files are part of the hash of a package (`[PKG-08]`) and of `input` (`[PKG-19]`), like its other files.
- `asterion audit` (`[PKG-12]`) says for each package whether it has C files, and which libraries of the machine it asks for.

**What it does not cover:**
- C code that has to be prepared first, for example with `configure` or a generator. The prepared files are committed to the package.
- C++, assembly, and other languages.
- A library that exists only in compiled form.

**Open questions:**
- Whether `define` may differ by operating system, and how (`[MOD-26]` has file names per platform, which C files could use as well).
- Whether the compiler brings its own C library for every kind of machine, as Zig does, or needs one installed.
- Whether optimisation of C code follows the kind of build, or is fixed.
