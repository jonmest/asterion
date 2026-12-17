# JSON

**What:** How values are turned into JSON and back.

**Why later:** This can be a library with a little help from `deriving`.

**Come back when:** The first program that reads or sends data.

## Rules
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
- **[MOD-21]** **Decoding opaque types:** An opaque type derives `Decode` by naming a validating function from its own module. The function returns `Name`, and its only effect is `Fail[X]`, where `X` implements `Display`. Its one parameter is the wrapped type, or the opaque type itself if that is a record or sum type. If it fails, decoding fails with that error. Plain `Decode` or `Codec` on an opaque type is a compile-time error.
  ```ml
  pub opaque type Email = String deriving (Eq, Encode, Decode(parse))

  pub fn parse(text: String) -> Email does Fail[EmailError] {
    if text.contains("@") { Email(text) } else { Fail.raise(MissingAt) }
  }
  ```
