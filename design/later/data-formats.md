# JSON

**What:** How values are turned into JSON and back.

**Why later:** The library is there. `deriving` for it is not yet.

**Come back when:** The first program that reads or sends data.

## Rules
`[TYP-26]` and `[TYP-42]` are in the specification, with the type `Json` and the traits `Encode` and `Decode` (`[TYP-56]`). What is here is how `deriving` writes the implementations for the types of a program.

- **[TYP-39]** When decoding a record, a missing field of type `Option[T]` becomes `None`; any other missing field is an error. Fields that the type does not declare are ignored. Variants that the type does not declare are an error.
- **[MOD-21]** **Decoding opaque types:** An opaque type derives `Decode` by naming a validating function from its own module. The function returns `Name`, and its only effect is `Fail[X]`, where `X` implements `Display`. Its one parameter is the wrapped type, or the opaque type itself if that is a record or sum type. If it fails, decoding fails with that error. Plain `Decode` or `Codec` on an opaque type is a compile-time error.
  ```ml
  pub opaque type Email = String deriving (Eq, Encode, Decode(parse))

  pub fn parse(text: String) -> Email does Fail[EmailError] {
    if text.contains("@") { Email(text) } else { Fail.raise(MissingAt) }
  }
  ```
