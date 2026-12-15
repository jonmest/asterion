# 07 — Foreign Function Interface (FFI) & Target Interop

## 1. Foreign Declarations (`extern`)
- **[FFI-01]** Foreign functions are declared inside target-tagged `extern` blocks:
  ```ml
  extern "c" {
    fn sqlite3_open(path: CStr, db: mut Ptr[SqliteDb]) -> i32 / {IO}
  }

  extern "js" from "date-fns" {
    fn format(date: JsValue, fmt: String) -> String
  }
  ```
- **[FFI-02]** Every `extern` declaration SHALL specify explicit parameter types, return type, and effect row.
- **[FFI-03]** An `extern` declaration MAY omit `/ { ... }` to assert that the foreign function is observationally pure (e.g., deterministic math or formatting); this assertion is a trusted FFI boundary and is NOT verified by the compiler.
- **[FFI-04]** Foreign code SHALL NOT be invoked directly from a pure Asterion function unless the `extern` declaration is marked pure per `[FFI-03]` or its declared effects are locally handled.

## 2. Boundary Safety: Nullability & Exceptions
- **[FFI-05]** Raw `null` and `undefined` (JS) or null pointers (C) SHALL NOT enter Asterion value space untyped.
- **[FFI-06]** On the JS target, an `extern "js"` return type of `Option[T]` SHALL automatically map JS `null` and `undefined` to `None`, and any other value to `Some(v)`.
- **[FFI-07]** On the JS target, an `extern "js"` function returning `Result[T, JsError]` (or declaring `/ {Fail[JsError]}`) SHALL wrap the foreign call in a `try`/`catch` boundary, converting thrown JS exceptions into `Err(JsError)` or `Fail.raise(JsError)`.
- **[FFI-08]** An uncaught JS exception escaping an `extern "js"` function that did NOT declare `Result` or `Fail` SHALL trigger an unrecoverable `panic`.
- **[FFI-09]** On the native C target, nullable C pointers SHALL be typed as `Option[Ptr[T]]` (mapping `NULL` to `None`, non-null to `Some(ptr)` with null-pointer optimization).

## 3. JavaScript Target Interop & `.d.ts` Emission
- **[FFI-10]** Each Asterion module compiled to the JS target SHALL emit a standard ES module (`.js`) alongside a matching TypeScript declaration file (`.d.ts`) and source map (`.js.map`).
- **[FFI-11]** Exported (`pub`) Asterion types map to JS and TypeScript as follows:
  - `i8`–`i32`, `u8`–`u32`, `f32`, `f64` -> `number`
  - `i64`, `u64` -> `bigint` (exact 64-bit semantics per `[TYP-05]`)
  - `Bool` -> `boolean`, `String` -> `string`, `Unit` -> `undefined`
  - Records -> plain JS objects (`{ field: val }`)
  - Sum types -> discriminated unions (`{ readonly tag: "Variant", ... }`) per `[TYP-12]`
  - Opaque types -> TypeScript branded types (preventing accidental mixing in TS callers)
- **[FFI-12]** An `extern "js"` function returning a JS `Promise[T]` MAY be typed as returning `T / {Async}`; the JS backend SHALL await the promise transparently within Asterion's `Async` effect runtime.
- **[FFI-13]** An opaque `JsValue` type is provided in the JS target standard library for passing untyped foreign handles (e.g., DOM nodes, third-party library instances) safely across `extern "js"` boundaries without exposing raw JS semantics to Asterion code.

## 4. Native C ABI Interop
- **[FFI-14]** On native targets, `extern "c"` functions follow the platform C ABI (`cdecl` / System V / Win64).
- **[FFI-15]** Only C-ABI-compatible types MAY cross an `extern "c"` boundary: fixed-width numeric primitives, `Bool`, `Ptr[T]`, `Option[Ptr[T]]`, `CStr`, function pointers, and `unboxed` records whose fields are C-ABI-compatible.
- **[FFI-16]** Asterion `String` values are UTF-8 and NOT null-terminated; passing strings to C requires explicit conversion to `CStr` (null-terminated) or passing `(Ptr[u8], usize)`.
- **[FFI-17]** Native FFI calls SHALL NOT invoke Asterion effect operations or suspend across C stack frames; callbacks passed to C SHALL be pure (or handle all effects internally).

## 5. Modes Across FFI Boundaries
- **[FFI-18]** A `local` value or `Slice[T]` passed to an `extern` function SHALL NOT be retained by the foreign code after the call returns.
- **[FFI-19]** Foreign resources requiring explicit cleanup (e.g., file descriptors, database handles, manual allocations) SHOULD be wrapped in an opaque type per `[MOD-13]` and exposed through a scoped helper per `[MODE-25]`.

## 6. Target Isolation & Architecture
- **[FFI-20]** `extern "c"` blocks are compiled only on native targets; `extern "js"` blocks are compiled only on the JS target.
- **[FFI-21]** To keep domain modules portable, target-specific `extern` adapters SHALL be isolated in dedicated adapter modules (e.g., `adapter_native.ast` / `adapter_js.ast`) that implement shared domain `effect` handlers.
