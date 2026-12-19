# 03 — Type System, Data & Traits

## 1. Primitive Types
- **[TYP-01]** Signed integers: `i8`, `i16`, `i32`, `i64`; unsigned integers: `u8`, `u16`, `u32`, `u64`, `usize`.
- **[TYP-02]** Floating-point types: `f32`, `f64` (IEEE 754 binary32 and binary64).
- **[TYP-03]** Scalar & text primitives: `Bool` (`true | false`), `Char` (Unicode scalar value), `String` (immutable UTF-8).
- **[TYP-04]** Special types:
  - `Unit` (written `()`): single-inhabitant type for expressions that produce no value.
  - `Never`: uninhabited bottom type for diverging expressions (`panic`, `return`, `break`, effect operations returning `Never`); `Never` unifies with any expected type. It implements `Display` and `Debug`, whose functions are never called, because there is no value of it.

## 2. Records & Tuples
- **[TYP-06]** Record types are nominal and declared with `type Name = { field: Type, ... }`.
- **[TYP-07]** Records are immutable by default; `{ expr with field: val }` produces a new record copying all unspecified fields from `expr`.
- **[TYP-09]** Tuples `(T1, T2, ...)` are structural, fixed-length product types; 1-tuples are not distinct from `T1`.

## 3. Algebraic Data Types (Sum Types)
- **[TYP-10]** Sum types are nominal and declared with `type Name[T] = Variant1(...) | Variant2 { ... }`.
- **[TYP-11]** Variants MAY carry zero payload, positional fields, or labeled fields.
- **[TYP-40]** **Writing variants:** Where the expected type is known, a variant is written by name alone, both in patterns and in expressions: `match status { Open => ... }`. The same holds inside the module that declares it, if only one type there has a variant of that name, and for the variants of `Option` and `Result` (`[MOD-19]`). Elsewhere it is written with its type: `Status.Open`. Importing a type does not import its variants.
  - If a type that is created by its own name, such as a record, has the same name as the variant, the name alone means that type. A trait, an effect, or another type of the same name does not hide the variant, because none of them is a value: where `Msg` is expected, `Add` is the variant `Msg.Add`, although the prelude has a trait `Add`.
  - In a call, an argument that is such a variant, or an array or tuple that contains one, is checked after the other arguments and before closures (`[TYP-41]`) if the type of its parameter is not known yet, so `play(0, [Go], app.step)` finds the type of `Go` from `app.step`. In an array, such elements are checked after the others. A closure whose parameter types are all written gives them to its parameter before such variants are checked, and only its body waits until last, so `one(Go, fn(_: A) 1)` finds the type of `Go` as well.
  - The effects of a call find the type of such a variant as well. Before the variants among the arguments and the closures are checked, each effect of the called function is compared with the effects that the code around the call can have (`[EFF-06]`). If exactly one of those has the same name, and the type arguments of the two can be the same, they are the same: with `fn on_click[M](message: M) -> Unit does Page[M]`, `on_click(Save)` in a function with `does Page[Msg]` finds that `Save` is a `Msg`. If several have the name, as in `does Page[A], Page[B]`, nothing is decided there, and `[EFF-07]` compares the rows later.
  - The effects that the code around a call can have are those of the function, closure, or block after a call that it is in, and those that a `handle` around it catches. For a closure that is an argument, they include those that the variable for more effects in the type of its parameter stands for, which can only be effects that the code around that call can have: with `fn section[M, E](title: String, body: fn() -> Unit does (Ui[M], E)) -> Unit does Ui[M], E`, `section("New") { action("Add", Add) }` in a function with `does Ui[Msg]` finds that `M` is `Msg` before the block is checked, and then that `Add` is a `Msg`. A test can only fail besides them (`[MOD-23]`). If the effects are not all known, as for a closure that is not an argument and has no written effects, or for a `handle` that does not write the type arguments of the effect it catches, nothing is decided.
  - This happens when the call is checked, so the statements after it use what it found: with `fn tree[M, E](body: fn() -> Unit does (Page[M], E)) -> Html[M] does E`, `let shown = tree(fn() view())` where `view` has `does Page[Msg]` makes `shown` an `Html[Msg]`, and `click(shown) == Some(Save)` in the next statement finds the type of `Save`. Statements that come later never decide the type of a variant in an earlier one.
- **[TYP-13]** Type aliases (`type Alias = ExistingType`) are transparent and interchangeable with their target; use `opaque type` per `[MOD-13]` for nominal abstraction. The variants of the target are written after the alias as after the target, as in `Alias.Open`. A message that says which type is expected names an alias without type arguments as the code writes it, as in "should be `Card` (which is `View`)". Where the two types are shown under each other (`[ARC-22]`), the alias is named before the expected one, as in `expected (`Card`):`.

## 4. Generics & Type Inference
- **[TYP-14]** Parametric polymorphism uses square brackets (`fn swap[A, B](pair: (A, B)) -> (B, A)`).
- **[TYP-15]** Type inference is bidirectional Hindley-Milner: local `let` bindings, closures, and expressions are inferred without annotations.
- **[TYP-41]** A local `let` binding SHALL NOT be generic: a closure such as `fn(x) x` gets one concrete type from its uses. If a type cannot be determined, the compiler asks for an annotation. In a call, closures are checked after all other arguments, so `items.map(|item| item.price)` knows the type of `item`.
- **[TYP-16]** Top-level `fn` declarations SHALL specify explicit parameter types, return types, and effect clauses (omitting the effect clause denotes purity). Top-level `let` declarations SHALL specify an explicit type.
- **[TYP-17]** Implicit type conversions or numeric widening (e.g., `i32` to `i64`, `i64` to `f64`) are NOT permitted; conversions SHALL be explicit. When a number without a suffix has the wrong type for this reason, and other code decided its type, such as a parameter that it was passed to before, the message points at that code.
- **[TYP-18]** A typed hole (`?name`) unifies with the expected type in checking mode (or a fresh type variable in inference mode) and emits a non-fatal diagnostic reporting the expected type, active effects, and in-scope bindings.

## 5. Traits & Coherence
- **[TYP-19]** Traits define ad-hoc polymorphic interfaces: `trait Eq { fn eq(local self, other: local Self) -> Bool }`.
- **[TYP-20]** Generic type parameters MAY carry trait bounds: `fn dedup[T: Ord + Debug](xs: List[T]) -> List[T]`.
  - A type or an effect MAY have them as well: `type Sorted[T: Ord] = { items: Array[T] }`. Every place that names `Sorted[X]`, and every value of it that is created, SHALL meet them, so `X` has to implement `Ord`. A declaration that has a `Sorted[T]` does not get `T: Ord` from it, and writes the bound itself, as in `fn smallest[T: Ord](of: Sorted[T]) -> Option[T]` or `impl[T: Ord] Debug for Sorted[T]`. `deriving` keeps the bounds of the type.
- **[TYP-21]** Trait implementations (`impl Trait for Type { ... }`) SHALL obey the **orphan rule** to preserve global coherence: either `Trait` or `Type` SHALL be defined in the current package.
- **[TYP-22]** Two implementations of the same trait SHALL NOT be able to apply to the same type. This includes generic ones: `impl[T] Show for List[T]` and `impl Show for List[i32]` conflict.
- **[TYP-23]** Operators call prelude traits: `+ - * / %` call `Add`, `Sub`, `Mul`, `Div`, and `Rem`; unary `-` calls `Neg`; `==` and `!=` call `Eq`; `<`, `<=`, `>`, and `>=` call `Ord`. Both operands SHALL have the same type. `&&`, `||`, and `!` work only on `Bool`.
- **[TYP-34]** **Associated types:** A trait MAY declare types that each implementation chooses. They are written `Self.Item` inside the trait and `I.Item` for a type parameter `I`. A bound MAY fix one: `fn total[I: Iter[Item = i32]](items: I) -> i32`. The fields of a record, a type with variants, or an `opaque` type MAY have such types, as in `type Firsts[I: Iter] = { first: Option[I.Item] }`. Where the type argument is known, the field has the type that its implementation chooses, so a `Firsts[Array[i32]]` has a `first` of type `Option[i32]`.
  ```ml
  trait Iter {
    type Item
    type State
    fn start(self) -> Self.State
    fn next(self, state: Self.State) -> Option[(Self.Item, Self.State)]
  }
  ```
- **[TYP-35]** **Conditional implementations:** An implementation MAY put bounds on its type parameters: `impl[T: Eq] Eq for List[T] { ... }`. `deriving` adds these bounds automatically. Bounds apply only to type parameters, so looking for an implementation always ends. For the same reason, `deriving` cannot ask for a trait of a type such as `I.Item`: a field of such a type needs a bound that fixes it, as in `type Totals[I: Iter[Item = i32]]`, or the implementation is written by hand for the types that need it.
- **[TYP-36]** **Required traits and default methods:** `trait Ord: Eq { ... }` requires every type that implements `Ord` to implement `Eq`. A trait function MAY have a body, which is used when an implementation leaves the function out. A required trait MAY fix an associated type, as a bound does (`[TYP-34]`): with `trait Numbers: Iter[Item = i32]`, a type implements `Numbers` only if its `Item` is `i32`, and for `T: Numbers`, `T.Item` is `i32`. The type MAY contain `Self` and its associated types, as in `trait Pairs: Iter[Item = (Self.Key, Self.Key)]`. Two bounds SHALL NOT fix the same type differently, also through the traits that they require.
- **[TYP-37]** **Functions without `self`:** A trait MAY contain functions without a `self` parameter. They are called on the type: `T.decode(input)`.
- **[TYP-38]** Traits SHALL NOT have type parameters of their own, and type parameters SHALL stand for complete types, not for generic types such as `List` without its argument. Both MAY be reconsidered after v1.

## 6. Built-In Deriving
- **[TYP-24]** Types MAY automatically generate implementations for standard traits via `deriving (Eq, Ord, Debug)`. `Encode` and `Decode` of `std/json` can be derived too (`[TYP-39]`). `Display` is written by hand, because text for people cannot be generated, but an opaque type MAY forward it.
- **[TYP-25]** Deriving a trait on a record or sum type succeeds if and only if all of its field and payload types implement that trait. Derived `Ord` compares fields in declaration order, and variants by their position.
- **[TYP-27]** Opaque types MAY forward traits via `deriving (...)` per `[MOD-17]` without exposing their underlying representation.

## 7. Core Standard Types
- **[TYP-28]** `Option[T]` (`Some(T) | None`) replaces `null` across the entire language and standard library.
- **[TYP-29]** `Result[T, E]` (`Ok(T) | Err(E)`) holds a success or a failure as a value. Functions that can fail use the effect `Fail` instead (`[EFF-40]`).
- **[TYP-30]** Standard collections are immutable values. Their costs are part of their definition:

  | Type | Structure | Cheap operations |
  |---|---|---|
  | `Array[T]` | Contiguous memory. `[a, b]` creates one. | Reading by index |
  | `List[T]` | Linked list. `[a, b]` creates one where a list is expected (`[EXP-49]`). | Adding and removing at the front |
  | `Map[K, V]`, `Set[T]` | Balanced tree, where keys implement `Ord` | Finding, adding, and removing, all in logarithmic time |

  `Map` and `Set` are iterated in key order, so results are the same on every run and target, and equal maps always behave the same.

## 8. Monomorphization & Dispatch
- **[TYP-32]** **No Polymorphic Recursion:** A generic function, type, or effect row SHALL NOT refer to itself with ever-growing type arguments, directly or through others. For example, `type Nested[T] = End | More(T, Nested[(T, T)])` is a compile-time error, because it would need infinitely many copies.
- **[TYP-33]** **No Trait Objects in v1:** Dynamic trait dispatch (`dyn Trait`) is NOT included in v1; runtime polymorphism SHALL be expressed using closures or algebraic effects.

## 9. Numbers
These rules hold in every build and on every target.
- **[TYP-43]** **Overflow:** Integer arithmetic whose result does not fit its type panics. The functions `wrapping_add`, `saturating_add`, and `checked_add` (which returns an `Option`), and their equivalents for the other operators, choose a different behavior. `checked_div` and `checked_rem` also return `None` if the divisor is zero. Division and remainder have no wrapping or saturating function.
- **[TYP-44]** **Division:** Integer `/` rounds toward zero, and the result of `%` has the sign of the left operand. Dividing by zero panics.
- **[TYP-45]** **`usize`:** Used for sizes and indices. It holds 0 to 2^53 - 1 on every target, so it is exact on JS as well.
- **[TYP-46]** **Conversions:** `to_i64()` and similar functions exist only where every value fits. Otherwise the function is `try_to_i32()` and returns an `Option`. Float to integer drops the fraction. Integer to float, where precision can be lost, is `round_to_f64()`. `f64` to `f32` is `round_to_f32()`, which gives the nearest `f32` as IEEE 754 rounds: a number beyond the largest `f32` becomes infinity, and `NaN` stays `NaN`. Each number type has exactly one of these three functions for each other number type. If a program asks for one that a type does not have, such as `to_i32()` for a `usize`, the message names the one that it has and says why.
- **[TYP-47]** **Floats:** Arithmetic follows IEEE 754. Comparison does not, so that `x == x` always holds and floats can be sorted and used as keys: `NaN` equals itself and is greater than every other number, and `-0.0` equals `0.0`. Functions such as `sin` MAY differ between targets in the last digits.
- **[TYP-53]** **Reading numbers:** Each type for whole numbers has a function `parse(text: String)`, such as `i32.parse("-12")`. The text consists of an optional `-` and decimal digits, and nothing else. Other text fails with `ParseError.NotANumber`, and a number that does not fit the type with `ParseError.OutOfRange`. `ParseError` is in `std/number`. `f32.parse` and `f64.parse` read the same text, which can go on with `.` and more digits, and then with `e` or `E`, an optional `+` or `-`, and digits: `-1.5`, `2.5e-3`. The result is the nearest number of the type, and a number that is too large for the type fails with `OutOfRange`.
- **[TYP-57]** **Numbers of characters:** `code()` gives the Unicode scalar value of a `Char` as a `u32`: `'a'.code()` is 97. `Char.from_code(n)` gives the character with that value, or `None` if there is none: for numbers above `0x10FFFF`, and for those from `0xD800` to `0xDFFF`. `is_digit()` says whether a character is one of `0` to `9`.
- **[TYP-58]** `Option` has the functions `is_some()` and `is_none()`, and `Result` has `is_ok()` and `is_err()`. Each gives a `Bool`.
- **[TYP-59]** **Working with options and results:** A function that takes a function passes on its effects.
  - `Option[T]` has `map(change)`, `and_then(next)` for a function that gives an `Option` itself, `filter(condition)`, `or(other)` for another `Option` if this one is `None`, `or_else(make)` for a function that gives another `Option` only if this one is `None`, `unwrap_or(default)`, `unwrap_or_else(make)`, `ok_or(error)`, which gives a `Result`, `ok_or_else(make)`, which gives a `Result` with the error that `make` gives, `flatten()` for an `Option[Option[T]]`, `zip(other)` for a pair if both are `Some`, `or_fail(error)`, which gives the value or fails with `error` (`does Fail[E]`), and `to_array()` with no element or one.
  - `Result[T, E]` has `map(change)`, `map_err(change)`, `and_then(next)`, `or(other)` for another `Result` if this one is `Err`, `or_else(next)`, where `next` gets the error and gives a `Result` whose error type may differ, `unwrap_or(default)`, `unwrap_or_else(make)`, where `make` gets the error, `ok()` and `err()`, which give an `Option`, and `or_fail()`, which gives the value or fails with the error (`does Fail[E]`): it is the opposite of `try`.
  - `expect(message)` of both gives the value, and panics with the message if there is none. It is for a value that can only be missing through a bug.
- **[TYP-60]** **Working with arrays and lists:** `Array[T]` and `List[T]` have the same functions, and each gives its own kind back. A function that takes a function passes on its effects, and calls it for the elements in their order.
  - Asking: `len()`, `is_empty()`, `first()`, `last()`, `find(condition)`, `find_map(change)` for the first value that `change` gives as `Some`, `position(condition)` for the place of the first element that fits, `any(condition)`, `all(condition)`, and `count(condition)`. With `T: Eq`: `contains(item)`. With `T: Ord`: `min()` and `max()`, which give an `Option`, and `min_by(compare)` and `max_by(compare)` for a function that gives an `Ordering` and has no effects, with the first one of several that are equal.
  - New ones: `map`, `filter`, `filter_map(change)` for a function that gives an `Option`, `flat_map(change)` for a function that gives several elements, `flatten()` for an array of arrays or a list of lists, `partition(condition)` for a pair of those that fit and those that do not, `concat(others)`, `reverse()`, `take(count)` and `skip(count)`, which give fewer elements if there are not enough, `zip(others)` for pairs up to the end of the shorter one, `enumerate()` for pairs of a place and an element, and `join(separator)` for an array or list of `String`.
  - Order: `sort()` with `T: Ord`, `sort_by(compare)` for a function that gives an `Ordering` and has no effects, and `sort_by_key(key)` with `K: Ord` for a function that gives a key and has no effects. Elements that are equal, or whose keys are equal, keep their order.
  - Only arrays: `push(item)` for an array with one more element at the end, `set(position, item)` for an array with one element replaced, which panics if the position is not in the array, and `slice(from, to)` for the elements from `from` up to, but not including, `to`. `slice` panics if `from` is larger than `to`, or `to` larger than the length.
  - `fold(start, combine)` combines all elements into one value, and `sum()` with `T: Add` adds them all, or gives `None` if there are no elements.
- **[TYP-61]** **Working with maps and sets:** The elements of a `Map` and of a `Set` are in the order of their keys, in every function and when they are iterated. If two keys are equal by `Ord`, the one that was there first stays, and for a set that is the element of the set that the function is called on.
  - `Map[K, V]` has `Map.from_array(pairs)`, where a later pair with the same key wins, `get_or(key, default)`, `get_or_else(key, make)`, `update(key, change)` where `change` gets an `Option` and gives the new value, `map_values(change)`, `filter(condition)` and `fold(start, combine)`, whose functions get the key and the value, `merge(other)`, where `other` wins for a key that both have, `merge_with(other, combine)` where `combine(mine, theirs)` gives the value for a key that both have, and `first()` and `last()` for the pair with the smallest and the largest key.
  - `Set[T]` has `Set.from_array(items)`, `union(other)`, `intersection(other)`, `difference(other)` for the elements that `other` does not have, `is_subset(other)`, `is_disjoint(other)`, `map(change)`, `filter(condition)`, `fold(start, combine)`, `first()`, and `last()`.
  - Both implement `Debug` with text that looks like the code that creates them (`[TYP-50]`), with the elements in their order: `Map.from_array([(1, "a"), (2, "b")])` and `Set.from_array([1, 2])`.
- **[TYP-54]** **Exact numbers:** `Decimal` in `std/decimal` is a number with decimal places that is exact: `0.1 + 0.2 == 0.3`. It has no largest value. It implements `Add`, `Sub`, `Mul`, `Neg`, `Eq`, `Ord`, `Display`, and `Debug`, and not `Div`, because a division such as `1 / 3` has no exact result.
- **[TYP-55]** A `Decimal` has one form: zeros at the end are not kept, so `1.50` and `1.5` are the same value, and `decimal_places()` of both is 1. `Decimal.parse(text)` reads an optional `-`, digits, and optionally `.` and more digits, and fails with `ParseError.NotANumber` for other text. `Decimal.zero()` is 0, and `Decimal.from(n: i64)` is a whole number. `Display` gives the shortest text, such as `1.5`. `with_places(n)` gives text with exactly `n` decimal places, such as `1.50`, and fails with `DecimalError.TooManyPlaces` if the value has more.
- **[TYP-56]** **JSON values:** `std/json` has the type `Json` with the variants `Null`, `Boolean(Bool)`, `Number(f64)`, `Text(String)`, `List(Array[Json])`, and `Object(Array[(String, Json)])`. `Json.parse(text)` fails with `DecodeError`, and `to_text()` gives the text without spaces, with the fields in their order. The trait `Encode` has `fn encode(self) -> Json`, and `Decode` has `fn decode(json: Json) -> Self does Fail[DecodeError]`. `DecodeError` has the place in the input and the problem. `json.encode_text(value)` and `json.decode_text(text)` go from a value to text and back. A `Number` that is not finite has no JSON and is written as `null`; `-0` keeps its sign. Both traits also have `is_text()`, which is true for `String` and decides the form of a `Map`, and `can_be_null()`, which is true for `Unit`, `Json`, and `Option` and decides the form of `Some(x)` (`[TYP-26]`). Both are false unless an implementation says otherwise.
- **[TYP-26]** **JSON format:** `Encode` and `Decode` use this format, which SHALL be identical on all targets. Changing it is a breaking change to the language.

  | Type | JSON |
  |---|---|
  | `i8`–`i32`, `u8`–`u32`, `usize` | number |
  | `i64`, `u64` | string of decimal digits |
  | `f32`, `f64` | number, or one of the strings `"NaN"`, `"Infinity"`, `"-Infinity"` |
  | `Bool`, `String`, `Char` | boolean, string, string |
  | `Decimal` | string, such as `"12.5"` |
  | `Time` | string, such as `"2026-12-18T19:31:52.004Z"` (`[PRG-14]`) |
  | `Unit` | `null` |
  | Record | object with the field names |
  | Variant without payload | `{"type": "Open"}` |
  | Variant with labeled fields | `{"type": "Placed", "id": 1}` |
  | Variant with positional fields | `{"type": "Paid", "values": [1, 2]}` |
  | Tuple, `Array`, `List`, `Set` | array |
  | `Map` | object if the keys are `String`, otherwise an array of pairs |
  | `None` | `null` |
  | `Some(x)` | `x`, or `{"some": x}` if values of its type can themselves be `null` |

  A labeled field cannot be called `type`, because that is a keyword, so names never collide. Decoding an `i64` or a `u64` also accepts a whole number from -(2^53 - 1) to 2^53 - 1, because a reader of JSON keeps such a number exactly; a larger number is refused, because a reader may have rounded it.
- **[TYP-42]** **Decoding limits:** Reading JSON SHALL limit how deep lists and objects are inside of each other to 128, and reject objects with duplicate field names. Errors SHALL say where in the input the problem is: the position of the character for text that is not JSON, and a path such as `items[3].price` for JSON that does not fit a type.
- **[TYP-39]** **Derived JSON:** `deriving (Encode, Decode)` writes the implementations for a record or a sum type. After `deriving`, the names `Encode` and `Decode` mean the traits of `std/json`, also without an import, unless the module has such a name of its own. `Codec` after `deriving` stands for both. Every type inside needs the trait too, and a type parameter gets it as a bound. When decoding a record, a missing field of type `Option[T]` becomes `None`; any other missing field is an error. Fields that the type does not declare are ignored. Variants that the type does not declare are an error. An opaque type follows `[MOD-21]`.
- **[TYP-48]** **Bits:** Bit operations are functions (`bit_and`, `bit_or`, `bit_xor`, `bit_not`, `shift_left`, `shift_right`). Shifting by the type's width or more panics.

## 10. Text
- **[TYP-49]** `String` has no `len()` and cannot be indexed, because both are ambiguous for Unicode text. It offers `byte_len()`, `chars()`, `to_bytes()` for its bytes in UTF-8, and search and split functions. `String.from_bytes(bytes)` returns the text for bytes that are UTF-8, and `None` for others. Strings are compared by Unicode scalar values, on JS as well.
- **[TYP-62]** **More functions of text and characters:** `repeat`, `pad_start`, `pad_end`, and `join` panic, and say that the text is too long, if the result would have more than 2^28 units of its encoding on the target. A text that gets too long in another way, such as with `${...}` in a loop, panics with the same words, at a length that depends on the target.
  - `to_upper()` and `to_lower()` give the text in capital and in small letters, by the rules of Unicode that do not depend on a language. One character can become several: `"ß".to_upper()` is `"SS"`.
  - `strip_prefix(start)` and `strip_suffix(end)` give the text without that part, or `None` if it is not there.
  - `char_count()` is the number of characters. `take(count)` and `skip(count)` give the first characters and the rest. `pad_start(count, fill)` and `pad_end(count, fill)` add the character `fill` until the text has `count` characters, and change nothing if it already has them.
  - A `Char` has `is_whitespace()`, which is true for what `trim` removes, `is_ascii_letter()` for `a` to `z` and `A` to `Z`, and `to_digit()`, which gives `Some` with the number for `0` to `9`.
- **[TYP-50]** `Display` produces text for people and `Debug` for developers. The `Display` text of a whole number is its decimal digits, with `-` before a negative one. That of a floating-point number is the shortest one that gives the same number and has a `.` or an exponent, such as `1.0`, `0.1`, or `1e21`. Numbers of 10^21 and more, and those below 10^-6, have an exponent. The others are `NaN`, `Infinity`, and `-Infinity`. That of a `Bool` is `true` or `false`, and a `Char` or `String` is its own text. `Debug` text looks like the code that creates the value, such as `Order { id: 1, name: "a" }`, `Circle(1)`, or `[1, 2]`. A `String` is in quotes there, with the escapes of `[LEX-16]`, and a `Char` as in `[LEX-15]`.
