# 03 — Type System, Data & Traits

## 1. Primitive Types
- **[TYP-01]** Signed integers: `i8`, `i16`, `i32`, `i64`; unsigned integers: `u8`, `u16`, `u32`, `u64`, `usize`.
- **[TYP-02]** Floating-point types: `f32`, `f64` (IEEE 754 binary32 and binary64).
- **[TYP-03]** Scalar & text primitives: `Bool` (`true | false`), `Char` (Unicode scalar value), `String` (immutable UTF-8).
- **[TYP-04]** Special types:
  - `Unit` (written `()`): single-inhabitant type for expressions that produce no value.
  - `Never`: uninhabited bottom type for diverging expressions (`panic`, `return`, `break`, effect operations returning `Never`); `Never` unifies with any expected type.
- **[TYP-05]** On the JS target, `i64` and `u64` SHALL preserve exact 64-bit semantics (e.g., via `BigInt`) rather than silently truncating to IEEE 754 `Number`.

## 2. Records & Tuples
- **[TYP-06]** Record types are nominal and declared with `type Name = { field: Type, ... }`.
- **[TYP-07]** Records are immutable by default; `{ expr with field: val }` produces a new record copying all unspecified fields from `expr`.
- **[TYP-08]** `unboxed type Name = { ... }` instructs the native backend to store the record flat inline (no heap boxing); `unboxed` is ignored or erased on the JS target without changing semantics.
- **[TYP-09]** Tuples `(T1, T2, ...)` are structural, fixed-length product types; 1-tuples are not distinct from `T1`.

## 3. Algebraic Data Types (Sum Types)
- **[TYP-10]** Sum types are nominal and declared with `type Name[T] = | Variant1(...) | Variant2 { ... }`.
- **[TYP-11]** Variants MAY carry zero payload, positional fields, or labeled fields.
- **[TYP-12]** On the JS target, sum types SHALL compile to tagged discriminated unions (e.g., `{ tag: "Variant", ... }`) with matching `.d.ts` definitions for TypeScript interop.
- **[TYP-13]** Type aliases (`type Alias = ExistingType`) are transparent and interchangeable with their target; use `opaque type` per `[MOD-13]` for nominal abstraction.

## 4. Generics & Type Inference
- **[TYP-14]** Parametric polymorphism uses square brackets (`fn map[A, B](xs: List[A], f: fn(A) -> B) -> List[B]`).
- **[TYP-15]** Type inference is bidirectional Hindley-Milner: local `let` bindings, closures, and expressions are inferred without annotations.
- **[TYP-16]** Top-level `fn` declarations SHALL specify explicit parameter types, return types, and effect clauses (omitting the effect clause denotes purity). Top-level `let` declarations SHALL specify an explicit type.
- **[TYP-17]** Implicit type conversions or numeric widening (e.g., `i32` to `i64`, `i64` to `f64`) are NOT permitted; conversions SHALL be explicit.
- **[TYP-18]** A typed hole (`?name`) unifies with the expected type in checking mode (or a fresh type variable in inference mode) and emits a non-fatal diagnostic reporting the expected type, active effects, and in-scope bindings.

## 5. Traits & Coherence
- **[TYP-19]** Traits define ad-hoc polymorphic interfaces: `trait Eq { fn eq(self, other: Self) -> Bool }`.
- **[TYP-20]** Generic type parameters MAY carry trait bounds: `fn dedup[T: Eq + Hash](xs: List[T]) -> List[T]`.
- **[TYP-21]** Trait implementations (`impl Trait for Type { ... }`) SHALL obey the **orphan rule** to preserve global coherence: either `Trait` or `Type` SHALL be defined in the current package.
- **[TYP-22]** Overlapping trait implementations for the same `(Trait, Type)` pair are a compile-time error.
- **[TYP-23]** Operators (`+`, `-`, `*`, `/`, `%`, `==`, `<`, etc.) desugar directly to standard prelude traits (`Add`, `Sub`, `Eq`, `Ord`, etc.).

## 6. Built-In Deriving
- **[TYP-24]** Types MAY automatically generate implementations for standard traits via `deriving (Eq, Ord, Hash, Debug, Codec)`.
- **[TYP-25]** Deriving a trait on a record or ADT succeeds if and only if all of its field/payload types implement that trait.
- **[TYP-26]**: In JSON mode, Codec encodes i64/u64 as decimal strings to prevent IEEE 754 precision loss, and i8–i32/u8–u32/f32/f64 as JSON numbers.
- **[TYP-27]** Opaque types MAY forward traits via `deriving (...)` per `[MOD-17]` without exposing their underlying representation.

## 7. Core Standard Types
- **[TYP-28]** `Option[T]` (`Some(T) | None`) replaces `null` across the entire language and standard library.
- **[TYP-29]** `Result[T, E]` (`Ok(T) | Err(E)`) represents recoverable failures as values.
- **[TYP-30]** `Array[T]` (contiguous, heap-allocated, fixed or growable), `Slice[T]` (borrowed/local view into contiguous memory), and `List[T]` (persistent immutable linked list) are distinct types with explicit performance characteristics.

## 8. Monomorphization & Dispatch
- **[TYP-31]** **Full Monomorphization:** Generic functions, generic types, and trait calls SHALL be fully monomorphized during Core-to-MIR lowering (`[ARC-14]`), specializing to concrete representations (including `unboxed` structs) with zero boxing overhead on native targets.
- **[TYP-32]** **No Polymorphic Recursion:** Polymorphic recursion (a generic function recursively calling itself with non-uniform/unbounded type instantiations) is a compile-time error in v1.
- **[TYP-33]** **No Trait Objects in v1:** Dynamic trait dispatch (`dyn Trait`) is NOT included in v1; runtime polymorphism SHALL be expressed using closures or algebraic effects.
