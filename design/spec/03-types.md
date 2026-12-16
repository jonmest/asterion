# 03 — Type System, Data & Traits

## 1. Primitive Types
- **[TYP-01]** Signed integers: `i8`, `i16`, `i32`, `i64`; unsigned integers: `u8`, `u16`, `u32`, `u64`, `usize`.
- **[TYP-02]** Floating-point types: `f32`, `f64` (IEEE 754 binary32 and binary64).
- **[TYP-03]** Scalar & text primitives: `Bool` (`true | false`), `Char` (Unicode scalar value), `String` (immutable UTF-8).
- **[TYP-04]** Special types:
  - `Unit` (written `()`): single-inhabitant type for expressions that produce no value.
  - `Never`: uninhabited bottom type for diverging expressions (`panic`, `return`, `break`, effect operations returning `Never`); `Never` unifies with any expected type.
- **[TYP-05]** On the JS target, `i64` and `u64` SHALL keep exact 64-bit semantics by using `BigInt`, and `f32` results SHALL be rounded to 32 bits.

## 2. Records & Tuples
- **[TYP-06]** Record types are nominal and declared with `type Name = { field: Type, ... }`.
- **[TYP-07]** Records are immutable by default; `{ expr with field: val }` produces a new record copying all unspecified fields from `expr`.
- **[TYP-08]** `unboxed type Name = { ... }` instructs the native backend to store the record flat inline (no heap boxing); `unboxed` is ignored or erased on the JS target without changing semantics. Only record types can be `unboxed`, and an unboxed record SHALL NOT contain itself.
- **[TYP-09]** Tuples `(T1, T2, ...)` are structural, fixed-length product types; 1-tuples are not distinct from `T1`.

## 3. Algebraic Data Types (Sum Types)
- **[TYP-10]** Sum types are nominal and declared with `type Name[T] = | Variant1(...) | Variant2 { ... }`.
- **[TYP-11]** Variants MAY carry zero payload, positional fields, or labeled fields.
- **[TYP-40]** **Writing variants:** Where the expected type is known, a variant is written by name alone, both in patterns and in expressions: `match status { Open => ... }`. The same holds inside the module that declares it, if only one type there has a variant of that name, and for the variants of `Option` and `Result` (`[MOD-19]`). Elsewhere it is written with its type: `Status.Open`. Importing a type does not import its variants.
  - If a type that is created by its own name, such as a record, has the same name as the variant, the name alone means that type.
- **[TYP-12]** On the JS target, sum types SHALL compile to tagged discriminated unions (e.g., `{ tag: "Variant", ... }`) with matching `.d.ts` definitions for TypeScript interop.
- **[TYP-13]** Type aliases (`type Alias = ExistingType`) are transparent and interchangeable with their target; use `opaque type` per `[MOD-13]` for nominal abstraction.

## 4. Generics & Type Inference
- **[TYP-14]** Parametric polymorphism uses square brackets (`fn swap[A, B](pair: (A, B)) -> (B, A)`).
- **[TYP-15]** Type inference is bidirectional Hindley-Milner: local `let` bindings, closures, and expressions are inferred without annotations.
- **[TYP-41]** A local `let` binding SHALL NOT be generic: a closure such as `|x| x` gets one concrete type from its uses. If a type cannot be determined, the compiler asks for an annotation. In a call, closures are checked after all other arguments, so `items.map(|item| item.price)` knows the type of `item`.
- **[TYP-16]** Top-level `fn` declarations SHALL specify explicit parameter types, return types, and effect clauses (omitting the effect clause denotes purity). Top-level `let` declarations SHALL specify an explicit type.
- **[TYP-17]** Implicit type conversions or numeric widening (e.g., `i32` to `i64`, `i64` to `f64`) are NOT permitted; conversions SHALL be explicit.
- **[TYP-18]** A typed hole (`?name`) unifies with the expected type in checking mode (or a fresh type variable in inference mode) and emits a non-fatal diagnostic reporting the expected type, active effects, and in-scope bindings.

## 5. Traits & Coherence
- **[TYP-19]** Traits define ad-hoc polymorphic interfaces: `trait Eq { fn eq(local self, other: local Self) -> Bool }`. Standard traits that only read their arguments SHALL take them as `local`, so using them does not consume a `unique` value.
- **[TYP-20]** Generic type parameters MAY carry trait bounds: `fn dedup[T: Eq + Hash](xs: List[T]) -> List[T]`.
- **[TYP-21]** Trait implementations (`impl Trait for Type { ... }`) SHALL obey the **orphan rule** to preserve global coherence: either `Trait` or `Type` SHALL be defined in the current package.
- **[TYP-22]** Two implementations of the same trait SHALL NOT be able to apply to the same type. This includes generic ones: `impl[T] Show for List[T]` and `impl Show for List[i32]` conflict.
- **[TYP-23]** Operators call prelude traits: `+ - * / %` call `Add`, `Sub`, `Mul`, `Div`, and `Rem`; unary `-` calls `Neg`; `==` and `!=` call `Eq`; `<`, `<=`, `>`, and `>=` call `Ord`. Both operands SHALL have the same type. `&&`, `||`, and `!` work only on `Bool`.
- **[TYP-34]** **Associated types:** A trait MAY declare types that each implementation chooses. They are written `Self.Item` inside the trait and `I.Item` for a type parameter `I`. A bound MAY fix one: `fn total[I: Iter[Item = i32]](items: local I) -> i32`.
  ```ml
  trait Iter {
    type Item
    type State
    fn start(local self) -> local Self.State
    fn next(local self, state: local Self.State) -> local Option[(Self.Item, Self.State)]
  }
  ```
- **[TYP-35]** **Conditional implementations:** An implementation MAY put bounds on its type parameters: `impl[T: Eq] Eq for List[T] { ... }`. `deriving` adds these bounds automatically. Bounds apply only to type parameters, so looking for an implementation always ends.
- **[TYP-36]** **Required traits and default methods:** `trait Ord: Eq { ... }` requires every type that implements `Ord` to implement `Eq`. A trait function MAY have a body, which is used when an implementation leaves the function out.
- **[TYP-37]** **Functions without `self`:** A trait MAY contain functions without a `self` parameter. They are called on the type: `T.decode(input)`.
- **[TYP-38]** Traits SHALL NOT have type parameters of their own, and type parameters SHALL stand for complete types, not for generic types such as `List` without its argument. Both MAY be reconsidered after v1.

## 6. Built-In Deriving
- **[TYP-24]** Types MAY automatically generate implementations for standard traits via `deriving (Eq, Ord, Hash, Debug, Encode, Decode)`. `Codec` is short for `Encode` and `Decode` together. `Arbitrary` (`[MOD-25]`) can be derived as well. `Display` is written by hand, because text for people cannot be generated, but an opaque type MAY forward it.
- **[TYP-25]** Deriving a trait on a record or sum type succeeds if and only if all of its field and payload types implement that trait. Derived `Ord` compares fields in declaration order, and variants by their position.
- **[TYP-26]** **JSON format:** `Encode` and `Decode` use this format, which SHALL be identical on all targets. Changing it is a breaking change to the language.

  | Type | JSON |
  |---|---|
  | `i8`–`i32`, `u8`–`u32`, `usize` | number |
  | `i64`, `u64` | string of decimal digits |
  | `f32`, `f64` | number, or one of the strings `"NaN"`, `"Infinity"`, `"-Infinity"` |
  | `Bool`, `String`, `Char` | boolean, string, string |
  | `Unit` | `null` |
  | Record | object with the field names |
  | Variant without payload | `{"type": "Open"}` |
  | Variant with labeled fields | `{"type": "Placed", "id": 1}` |
  | Variant with positional fields | `{"type": "Paid", "values": [1, 2]}` |
  | Tuple, `Array`, `List`, `Set` | array |
  | `Map` | object if the keys are `String`, otherwise an array of pairs |
  | `None` | `null` |
  | `Some(x)` | `x`, or `{"some": x}` if values of its type can themselves be `null` |

  A labeled field cannot be called `type`, because that is a keyword, so names never collide.
- **[TYP-42]** **Decoding limits:** Decoding SHALL limit nesting depth, 128 by default, and reject objects with duplicate field names. Errors SHALL say where in the input the problem is, such as `items[3].price`.
- **[TYP-39]** When decoding a record, a missing field of type `Option[T]` becomes `None`; any other missing field is an error. Fields that the type does not declare are ignored. Variants that the type does not declare are an error.
- **[TYP-27]** Opaque types MAY forward traits via `deriving (...)` per `[MOD-17]` without exposing their underlying representation. Decoding an opaque type always runs a validating function, per `[MOD-21]`.

## 7. Core Standard Types
- **[TYP-28]** `Option[T]` (`Some(T) | None`) replaces `null` across the entire language and standard library.
- **[TYP-29]** `Result[T, E]` (`Ok(T) | Err(E)`) represents recoverable failures as values.
- **[TYP-30]** Standard collections are immutable values. Their costs are part of their definition:

  | Type | Structure | Cheap operations |
  |---|---|---|
  | `Array[T]` | Contiguous memory. `[a, b]` creates one. | Reading by index; changing or appending when `unique` |
  | `Slice[T]` | A `local` view of part of an `Array` | Reading by index, taking a smaller slice |
  | `List[T]` | Linked list | Adding and removing at the front |
  | `Map[K, V]`, `Set[T]` | Balanced tree, where keys implement `Ord` | Finding, adding, and removing, all in logarithmic time |
  | `HashMap[K, V]`, `HashSet[T]` | Hash tree, where keys implement `Eq` and `Hash` | Finding, adding, and removing, in about constant time |

  `Map` and `Set` are iterated in key order, so results are the same on every run and target, and equal maps always behave the same.
- **[TYP-51]** **Hash collections:** `HashMap` and `HashSet`, in `std/hash`, are for large collections where finding a value has to be fast. Their internal order could differ between runs, so nothing SHALL reveal it: they do not implement `Iter`, `Encode`, or `Debug`, and have no `fold` or `first`. When the keys implement `Ord`, `to_map()` and `to_set()` give a sorted copy. The hash function MAY use a random start value, to protect servers from chosen keys that collide.

## 8. Monomorphization & Dispatch
- **[TYP-31]** **Compiling generics:** Both targets SHALL give the same results, so this affects only speed and size.
  - On native targets, generic functions, generic types, and trait calls SHALL be fully monomorphized during Core-to-MIR lowering (`[ARC-14]`): each concrete type gets its own copy, including `unboxed` structs, with zero boxing overhead.
  - On JS, each generic function SHOULD be emitted once and shared by all types, to keep downloads small. The trait implementations it needs are passed as extra arguments. The compiler MAY make separate copies where that helps.
- **[TYP-32]** **No Polymorphic Recursion:** A generic function, type, or effect row SHALL NOT refer to itself with ever-growing type arguments, directly or through others. For example, `type Nested[T] = | End | More(T, Nested[(T, T)])` is a compile-time error, because it would need infinitely many copies.
- **[TYP-33]** **No Trait Objects in v1:** Dynamic trait dispatch (`dyn Trait`) is NOT included in v1; runtime polymorphism SHALL be expressed using closures or algebraic effects.

## 9. Numbers
These rules hold in every build and on every target.
- **[TYP-43]** **Overflow:** Integer arithmetic whose result does not fit its type panics. The functions `wrapping_add`, `saturating_add`, and `checked_add` (which returns an `Option`), and their equivalents for the other operators, choose a different behavior.
- **[TYP-44]** **Division:** Integer `/` rounds toward zero, and the result of `%` has the sign of the left operand. Dividing by zero panics.
- **[TYP-45]** **`usize`:** Used for sizes and indices. It holds 0 to 2^53 - 1 on every target, so it is exact on JS and in JSON. Native targets are 64-bit only in v1.
- **[TYP-46]** **Conversions:** `to_i64()` and similar functions exist only where every value fits. Otherwise the function is `try_to_i32()` and returns an `Option`. Float to integer drops the fraction. Integer to float, where precision can be lost, is `round_to_f64()`.
- **[TYP-47]** **Floats:** Arithmetic follows IEEE 754. Comparison does not, so that `x == x` always holds and floats can be sorted and used as keys: `NaN` equals itself and is greater than every other number, and `-0.0` equals `0.0`. Functions such as `sin` MAY differ between targets in the last digits.
- **[TYP-48]** **Bits:** Bit operations are functions (`bit_and`, `bit_or`, `bit_xor`, `bit_not`, `shift_left`, `shift_right`). Shifting by the type's width or more panics.

## 10. Text
- **[TYP-49]** `String` has no `len()` and cannot be indexed, because both are ambiguous for Unicode text. It offers `byte_len()`, `chars()`, and search and split functions. Strings are compared by Unicode scalar values, on JS as well.
- **[TYP-50]** `Display` produces text for people and `Debug` for developers. `Hash` feeds a value into a hasher that the caller provides, so it gives the same result for the same hasher.
