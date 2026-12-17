# Calling C and JavaScript

**What:** What may be passed to foreign code, and how it is checked.

**Why later:** It depends on `backends.md`.

**Come back when:** Step 6 of `plan.md` starts. It needs to call JavaScript.

## Rules
- **[FFI-22]** The effect row of an `extern` declaration MAY contain only `IO` (`[PRG-08]`), `Async` (`[FFI-12]`), and `Fail` (`[FFI-07]`). Foreign code cannot perform an application's own effects; a handler function connects the two, per `[PRG-09]`.
- **[FFI-05]** Raw `null` and `undefined` (JS) or null pointers (C) SHALL NOT enter Asterion value space untyped.
- **[FFI-06]** On the JS target, an `extern "js"` return type of `Option[T]` SHALL automatically map JS `null` and `undefined` to `None`, and any other value to `Some(v)`.
- **[FFI-07]** On the JS target, an `extern "js"` function returning `Result[T, JsError]` (or declaring `does Fail[JsError]`) SHALL turn thrown exceptions and rejected promises into `Err(JsError)` or `Fail.raise(JsError)`.
- **[FFI-08]** An exception or rejected promise from an `extern "js"` function that did NOT declare `Result` or `Fail` is a `panic`.
- **[FFI-23]** **Checking values from JS:** Every value that comes from JS, as a result or as an argument to an Asterion function that JS calls, SHALL be checked against its declared type at run time, including the contents of records and arrays. For example, `3.7` is not an `i32`. Strings with broken surrogate pairs are rejected. A mismatch is treated like a thrown exception. Values of type `JsValue` are not checked until they are decoded.
- **[FFI-24]** **C calls that may block:** Calls to `extern "c"` functions with a non-empty effect row SHALL NOT hold up other tasks; the runtime moves them to separate threads. Pure ones run directly. Consecutive calls may run on different threads, so libraries that require one fixed thread are not supported in v1.
- **[FFI-09]** On the native C target, nullable C pointers SHALL be typed as `Option[Ptr[T]]` (mapping `NULL` to `None`, non-null to `Some(ptr)` with null-pointer optimization).
- **[FFI-10]** Each Asterion module compiled to the JS target SHALL emit a standard ES module (`.js`) alongside a matching TypeScript declaration file (`.d.ts`) and source map (`.js.map`).
- **[FFI-11]** Exported (`pub`) Asterion types map to JS and TypeScript as follows:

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

  `Option` and `Result` follow the rule for variants. A function with any other effect, or with `unique`, `local`, or `once` parameters, is not exported to JS.
- **[FFI-12]** An `extern "js"` function returning a JS `Promise[T]` MAY be typed as returning `T does Async`; the JS backend SHALL await the promise transparently within Asterion's `Async` effect runtime.
- **[FFI-13]** An opaque `JsValue` type is provided in the JS target standard library for passing untyped foreign handles (e.g., DOM nodes, third-party library instances) safely across `extern "js"` boundaries without exposing raw JS semantics to Asterion code.
- **[FFI-14]** On native targets, `extern "c"` functions follow the platform C ABI (`cdecl` / System V / Win64).
- **[FFI-15]** Only C-ABI-compatible types MAY cross an `extern "c"` boundary: fixed-width numeric primitives, `Bool`, `Ptr[T]`, `Option[Ptr[T]]`, `CStr`, function pointers, and `unboxed` records whose fields are C-ABI-compatible.
- **[FFI-16]** Asterion `String` values are UTF-8 and NOT null-terminated; passing strings to C requires explicit conversion to `CStr` (null-terminated) or passing `(Ptr[u8], usize)`.
- **[FFI-17]** Native FFI calls SHALL NOT invoke Asterion effect operations or suspend across C stack frames; callbacks passed to C SHALL be pure (or handle all effects internally).
- **[FFI-18]** A `local` value or `Slice[T]` passed to an `extern` function SHALL NOT be retained by the foreign code after the call returns.
- **[FFI-19]** Foreign resources requiring explicit cleanup (e.g., file descriptors, database handles, manual allocations) SHOULD be wrapped in an opaque type per `[MOD-13]` and exposed through a scoped helper per `[MODE-25]`.
- **[FFI-20]** `extern "c"` blocks are compiled only on native targets; `extern "js"` blocks are compiled only on the JS target. "The JS target" covers both browsers and server-side JS such as Node.
- **[FFI-21]** `extern` declarations SHOULD be kept in dedicated adapter modules, with one file per platform (`[MOD-26]`). A package can enforce this with layers (`[PKG-09]`).
