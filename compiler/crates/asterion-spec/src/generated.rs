// Generated from `design/spec/` by `cargo xtask codegen`. Do not edit.

use super::SpecRule;

impl SpecRule {
    /// `LEX-01`
    pub const LEX_01: Self = Self { id: "LEX-01", text: "Source files SHALL be encoded in valid UTF-8; invalid byte sequences are a compile-time error. A byte order mark at the start of a file is ignored." };
    /// `LEX-02`
    pub const LEX_02: Self = Self { id: "LEX-02", text: "The file extension for Asterion source files SHALL be `.ast`." };
    /// `LEX-03`
    pub const LEX_03: Self = Self { id: "LEX-03", text: "Whitespace characters (space `0x20`, horizontal tab `0x09`, carriage return `0x0D`, line feed `0x0A`) separate tokens and are otherwise insignificant, except where line feeds terminate expressions per `[LEX-25]`." };
    /// `LEX-04`
    pub const LEX_04: Self = Self { id: "LEX-04", text: "Line comments start with `//` and extend to the next line feed or EOF." };
    /// `LEX-05`
    pub const LEX_05: Self = Self { id: "LEX-05", text: "Doc comments start with `///`, contain Markdown, and attach to the immediately following declaration, field, variant, or operation. A doc comment at the top of a file, followed by a blank line, documents the module. Anywhere else, a doc comment is a compile-time error." };
    /// `LEX-06`
    pub const LEX_06: Self = Self { id: "LEX-06", text: "Block comments are delimited by `/*` and `*/` and SHALL support arbitrary nesting. A line break inside one counts as a line break." };
    /// `LEX-07`
    pub const LEX_07: Self = Self { id: "LEX-07", text: "Value, field, function, and module identifiers SHALL start with a lowercase ASCII letter (`a`–`z`) or `_`, followed by zero or more ASCII alphanumerics or `_` (`[a-z_][a-zA-Z0-9_]*`)." };
    /// `LEX-08`
    pub const LEX_08: Self = Self { id: "LEX-08", text: "Type, variant, trait, and effect identifiers SHALL start with an uppercase ASCII letter (`A`–`Z`), followed by zero or more ASCII alphanumerics or `_` (`[A-Z][a-zA-Z0-9_]*`)." };
    /// `LEX-09`
    pub const LEX_09: Self = Self { id: "LEX-09", text: "A standalone `_` is the wildcard token and SHALL NOT be bound as a readable identifier." };
    /// `LEX-10`
    pub const LEX_10: Self = Self { id: "LEX-10", text: "A typed hole is written `?` or `?name`, with no whitespace before the name. `[GRM-15]` distinguishes it from the postfix operator `?`." };
    /// `LEX-11`
    pub const LEX_11: Self = Self { id: "LEX-11", text: "The following tokens are reserved keywords and SHALL NOT be used as identifiers (`module` is reserved for future use):\n- Declarations: `module`, `import`, `pub`, `type`, `opaque`, `unboxed`, `trait`, `impl`, `effect`, `fn`, `let`, `mut`, `extern`, `test`, `deriving`\n- Control flow: `match`, `if`, `else`, `for`, `while`, `in`, `break`, `continue`, `return`, `defer`, `handle`, `resume`, `with`\n- Modes & literals: `local`, `unique`, `once`, `true`, `false`, `self`, `Self`" };
    /// `LEX-12`
    pub const LEX_12: Self = Self { id: "LEX-12", text: "Integer literals support decimal (`42`), hexadecimal (`0x2A`), octal (`0o52`), and binary (`0b101010`) forms, with optional `_` visual separators (`1_000_000`)." };
    /// `LEX-13`
    pub const LEX_13: Self = Self { id: "LEX-13", text: "Integer literals MAY carry an explicit type suffix (`i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`, `usize`).\n- A literal without a suffix takes the type expected at that point, so `let x: i64 = 5` is valid. If nothing is expected, it is an `i32`. Float literals work the same way and fall back to `f64`.\n- An integer literal is also accepted where a float is expected, if the float can represent it exactly.\n- A literal that does not fit its type is a compile-time error." };
    /// `LEX-14`
    pub const LEX_14: Self = Self { id: "LEX-14", text: "Floating-point literals require digits on both sides of `.` (`3.14`, not `.5` or `3.`), support scientific notation (`1e-9`, `2.5E4`), and optional `f32`/`f64` suffixes (default `f64`). Directly after a `.`, digits are a tuple index instead, so `pair.0.1` means `(pair.0).1`." };
    /// `LEX-15`
    pub const LEX_15: Self = Self { id: "LEX-15", text: "Character literals are delimited by single quotes (`'a'`, `'\\n'`, `'\\u{1F600}'`) and represent a single Unicode scalar value (`Char`). They support the escapes of `[LEX-16]`, with `\\'` instead of `\\\"`." };
    /// `LEX-16`
    pub const LEX_16: Self = Self { id: "LEX-16", text: "String literals are delimited by double quotes (`\"...\"`), are UTF-8 encoded, and support standard escapes (`\\n`, `\\r`, `\\t`, `\\\\`, `\\\"`, `\\$`, `\\u{...}`)." };
    /// `LEX-17`
    pub const LEX_17: Self = Self { id: "LEX-17", text: "Multiline raw strings are delimited by `\"\"\"`: the text starts on the line after the opening quotes, and the closing quotes are on a line of their own; leading indentation matching the closing `\"\"\"` is stripped at compile time. Escapes are not processed, but interpolation is; `$${` produces a literal `${`." };
    /// `LEX-18`
    pub const LEX_18: Self = Self { id: "LEX-18", text: "Unescaped `${expr}` inside a string literal is interpolation; nested `{` and `}` inside `expr` SHALL be balanced by the lexer. `{`, `}`, and `$` on their own are ordinary characters." };
    /// `LEX-19`
    pub const LEX_19: Self = Self { id: "LEX-19", text: "A tagged template consists of a value identifier immediately followed by a string literal with no intervening whitespace (`sql\"...\"`, `html\"...\"`)." };
    /// `LEX-20`
    pub const LEX_20: Self = Self { id: "LEX-20", text: "When lexing a tagged template, the lexer SHALL emit alternating static string fragment tokens and interpolated expression token streams, never concatenating them." };
    /// `LEX-21`
    pub const LEX_21: Self = Self { id: "LEX-21", text: "Delimiters: `( )`, `[ ]`, `{ }`" };
    /// `LEX-22`
    pub const LEX_22: Self = Self { id: "LEX-22", text: "Punctuation: `,`, `:`, `.`, `..`, `..=`, `->`, `=>`, `|`, `/`, `?`, `=`, `;`, `@`" };
    /// `LEX-23`
    pub const LEX_23: Self = Self { id: "LEX-23", text: "Operators:\n- Pipeline: `|>`\n- Arithmetic: `+`, `-`, `*`, `/`, `%`\n- Comparison: `==`, `!=`, `<`, `<=`, `>`, `>=`\n- Logical: `&&`, `||`, `!`" };
    /// `LEX-24`
    pub const LEX_24: Self = Self { id: "LEX-24", text: "The lexer SHALL NOT support user-defined custom infix operators in v1." };
    /// `LEX-25`
    pub const LEX_25: Self = Self { id: "LEX-25", text: "Semicolons (`;`) are optional; newlines end statements as defined in `[GRM-01]`–`[GRM-04]`." };
    /// `MOD-01`
    pub const MOD_01: Self = Self { id: "MOD-01", text: "Each `.ast` source file defines exactly one module; the module path is derived from the file path relative to the package source root (e.g., `src/domain/order.ast` maps to `domain/order`)." };
    /// `MOD-02`
    pub const MOD_02: Self = Self { id: "MOD-02", text: "Nested inline `module { ... }` blocks inside a file are NOT permitted in v1; file boundaries are module boundaries." };
    /// `MOD-03`
    pub const MOD_03: Self = Self { id: "MOD-03", text: "Test files MAY live alongside source files (e.g., `order_test.ast`) or in a dedicated `tests/` directory; test modules MAY import internal (`pub(pkg)`) or public items per `[MOD-10]`." };
    /// `MOD-04`
    pub const MOD_04: Self = Self { id: "MOD-04", text: "Module imports SHALL form a directed acyclic graph (DAG) across the entire workspace." };
    /// `MOD-05`
    pub const MOD_05: Self = Self { id: "MOD-05", text: "If module `A` transitively imports module `A`, the compiler SHALL reject the build and emit the full cycle path (e.g., `order -> billing -> user -> order`)." };
    /// `MOD-06`
    pub const MOD_06: Self = Self { id: "MOD-06", text: "Mutually recursive types or functions SHALL be defined within the same module." };
    /// `MOD-07`
    pub const MOD_07: Self = Self { id: "MOD-07", text: "All `import` declarations SHALL appear at the top of the file before any other declarations." };
    /// `MOD-08`
    pub const MOD_08: Self = Self { id: "MOD-08", text: "Imports are qualified by default (`import domain/order` binds `order`); selective unqualified imports (`import domain/order.{Order, confirm}`) and aliases (`import domain/order as ord`) are permitted. A selective import also binds the module's own name, so `order.replay` works after `import domain/order.{Order}`. If two imports, or an import and a declaration, give the same name, it is a compile-time error; use an alias." };
    /// `MOD-24`
    pub const MOD_24: Self = Self { id: "MOD-24", text: "**Looking up names:** Local variables come first, then the module's own declarations and imports, then the prelude. A local variable therefore hides a module of the same name: after `let order = ...`, `order.total` is a field. Types, effects, and traits share one namespace within a module." };
    /// `MOD-28`
    pub const MOD_28: Self = Self { id: "MOD-28", text: "**Finding variants:** The variants of a type can be used wherever the type itself is imported or declared: after `import shop_api.{OrderStatus}`, `Open` is available, and after `import shop_api`, `shop_api.Open`. Variants are not imported on their own. `OrderStatus.Open` always works and is needed in two cases:\n- Several types have a variant with that name. Writing only `Open` is then a compile-time error.\n- A record type, an alias, or an `opaque` type that wraps another has the same name, which then means that type." };
    /// `MOD-29`
    pub const MOD_29: Self = Self { id: "MOD-29", text: "**No duplicate names:** Names SHALL be unique among the declarations of a module, the fields of a record or variant, the variants of a type, the operations of an effect, the functions of a trait or implementation, the parameters and the type parameters of a declaration, and the variables of a pattern. The alternatives of an or-pattern are separate patterns (`[EXP-13]`)." };
    /// `MOD-09`
    pub const MOD_09: Self = Self { id: "MOD-09", text: "Wildcard imports (`import domain/order.*`) are NOT permitted; every unqualified symbol in scope SHALL be explicitly named." };
    /// `MOD-10`
    pub const MOD_10: Self = Self { id: "MOD-10", text: "All top-level declarations (`fn`, `type`, `trait`, `effect`, `let`) are module-private by default." };
    /// `MOD-11`
    pub const MOD_11: Self = Self { id: "MOD-11", text: "Visibility modifiers:\n- *(none)*: visible only within the declaring module.\n- `pub(pkg)`: visible to all modules within the same package (including package tests), hidden from external packages.\n- `pub`: visible to all modules and external packages." };
    /// `MOD-12`
    pub const MOD_12: Self = Self { id: "MOD-12", text: "A declaration SHALL NOT mention a type, trait, or effect that is less visible than itself. A `pub` function, for example, cannot return a private or `pub(pkg)` type." };
    /// `MOD-13`
    pub const MOD_13: Self = Self { id: "MOD-13", text: "An opaque type is declared with `pub opaque type Name = UnderlyingType` (or `pub(pkg) opaque type ...`)." };
    /// `MOD-14`
    pub const MOD_14: Self = Self { id: "MOD-14", text: "Outside the declaring module, an opaque type is nominal: its name is visible, but its constructor, fields, variants, and underlying representation are private and inaccessible." };
    /// `MOD-15`
    pub const MOD_15: Self = Self { id: "MOD-15", text: "An opaque type is a distinct type inside its module too. Only there can its content be reached:\n- If it wraps another type, as in `opaque type Email = String`, its name creates and opens it: `Email(text)`, and `let Email(text) = email`.\n- If it is a record or sum type, its fields and variants can be used as usual." };
    /// `MOD-16`
    pub const MOD_16: Self = Self { id: "MOD-16", text: "At runtime, an opaque type wrapping a single underlying type SHALL have zero representation overhead (erased to the underlying layout)." };
    /// `MOD-17`
    pub const MOD_17: Self = Self { id: "MOD-17", text: "An opaque type MAY selectively forward trait implementations from its underlying type via `deriving (Trait1, Trait2)`, provided the underlying type implements those traits. A trait with a function that returns a `Self` value, alone or inside another type, SHALL NOT be forwarded, because it could create values that skip the module's checks (e.g., `Add` or `Decode`)." };
    /// `MOD-18`
    pub const MOD_18: Self = Self { id: "MOD-18", text: "Opaque types SHALL NOT implicitly coerce to or from their underlying type across module boundaries." };
    /// `MOD-21`
    pub const MOD_21: Self = Self { id: "MOD-21", text: "**Decoding opaque types:** An opaque type derives `Decode` by naming a validating function from its own module. The function SHALL be pure and return `Result[Name, X]`, where `X` implements `Display`. Its one parameter is the wrapped type, or the opaque type itself if that is a record or sum type. If it returns `Err`, decoding fails with that error. Plain `Decode` or `Codec` on an opaque type is a compile-time error.\n```ml\npub opaque type Email = String deriving (Eq, Encode, Decode(parse))\n\npub fn parse(text: String) -> Result[Email, EmailError] {\n  if text.contains(\"@\") { Ok(Email(text)) } else { Err(MissingAt) }\n}\n```" };
    /// `MOD-19`
    pub const MOD_19: Self = Self { id: "MOD-19", text: "A small prelude is imported into every module. It contains exactly:\n- **Types:** the primitive types, `Option`, `Result`, `Ordering`, `List`, `Array`, `Slice`, `Map`, `Set`, `Range`, and `Secret` (`[RMT-11]`), with the variants of `Option` and `Result`.\n- **Effect:** `Fail`.\n- **Traits:** `Eq`, `Ord`, `Hash`, `Debug`, `Display`, `Encode`, `Decode`, `Iter`, and the operator traits `Add`, `Sub`, `Mul`, `Div`, `Rem`, and `Neg`.\n- **Functions:** `panic`, `assert`, `copy` (`[MODE-39]`), and `trace` (`[TOL-04]`)." };
    /// `MOD-20`
    pub const MOD_20: Self = Self { id: "MOD-20", text: "No I/O, clock, randomness, or environment effects SHALL exist in the prelude or as ambient globals." };
    /// `MOD-22`
    pub const MOD_22: Self = Self { id: "MOD-22", text: "`test \"name\" { ... }` declares a test at the top level of any module. Names SHALL be unique within a module. Tests can use private items of their own module and are left out of normal builds.\n```ml\ntest \"parse rejects text without @\" {\n  assert(parse(\"jon\") == Err(MissingAt))\n}\n```" };
    /// `MOD-23`
    pub const MOD_23: Self = Self { id: "MOD-23", text: "A test fails if it panics or if a `Fail` reaches the end of the test unhandled; otherwise it passes. `assert(condition)`, in the prelude, panics when the condition is false. All effects other than `Fail` SHALL be handled inside the test. The test runner, which is not part of the program, notices the panic and goes on with the next test." };
    /// `MOD-25`
    pub const MOD_25: Self = Self { id: "MOD-25", text: "**Property tests:** `forall` runs a test body for many generated inputs:\n```ml\ntest \"reversing twice changes nothing\" {\n  Check.forall(|items: List[i32]| {\n    assert(items.reverse().reverse() == items)\n  })\n}\n```\n- The input type SHALL implement `Arbitrary`, which can be derived. An opaque type implements it by hand, so that generated values pass its checks.\n- When an input fails, the runner searches for a smaller one that also fails, then reports it together with the seed that reproduces the run." };
    /// `MOD-27`
    pub const MOD_27: Self = Self { id: "MOD-27", text: "**Unchanged tests are skipped:** Because a test handles all its effects itself (`[MOD-23]`), it gives the same result until its code changes. `asterion test` therefore skips a test that passed before if neither the test nor anything it uses has changed, and reports how many it skipped. Code that the test uses is found through the compiler, not by file.\n- The compiler version, target, and build options count as part of the code. Tests that failed always run again, and so do tests that reach `extern` declarations outside the standard library.\n- Property tests use the same seed every time. `asterion test --all` runs every test and gives property tests a new seed." };
    /// `MOD-26`
    pub const MOD_26: Self = Self { id: "MOD-26", text: "A module MAY have a separate file for each platform: `clock.native.ast` and `clock.js.ast` both define the module `clock`. The suffixes are `native`, `js`, `browser`, and `node`; the last two are more specific than `js` and take priority over it.\n- All files of one module SHALL have the same public declarations and signatures.\n- A module without a file for the platform being built is a compile-time error only if something imports it." };
    /// `TYP-01`
    pub const TYP_01: Self = Self { id: "TYP-01", text: "Signed integers: `i8`, `i16`, `i32`, `i64`; unsigned integers: `u8`, `u16`, `u32`, `u64`, `usize`." };
    /// `TYP-02`
    pub const TYP_02: Self = Self { id: "TYP-02", text: "Floating-point types: `f32`, `f64` (IEEE 754 binary32 and binary64)." };
    /// `TYP-03`
    pub const TYP_03: Self = Self { id: "TYP-03", text: "Scalar & text primitives: `Bool` (`true | false`), `Char` (Unicode scalar value), `String` (immutable UTF-8)." };
    /// `TYP-04`
    pub const TYP_04: Self = Self { id: "TYP-04", text: "Special types:\n- `Unit` (written `()`): single-inhabitant type for expressions that produce no value.\n- `Never`: uninhabited bottom type for diverging expressions (`panic`, `return`, `break`, effect operations returning `Never`); `Never` unifies with any expected type." };
    /// `TYP-05`
    pub const TYP_05: Self = Self { id: "TYP-05", text: "On the JS target, `i64` and `u64` SHALL keep exact 64-bit semantics by using `BigInt`, and `f32` results SHALL be rounded to 32 bits." };
    /// `TYP-06`
    pub const TYP_06: Self = Self { id: "TYP-06", text: "Record types are nominal and declared with `type Name = { field: Type, ... }`." };
    /// `TYP-07`
    pub const TYP_07: Self = Self { id: "TYP-07", text: "Records are immutable by default; `{ expr with field: val }` produces a new record copying all unspecified fields from `expr`." };
    /// `TYP-08`
    pub const TYP_08: Self = Self { id: "TYP-08", text: "`unboxed type Name = { ... }` instructs the native backend to store the record flat inline (no heap boxing); `unboxed` is ignored or erased on the JS target without changing semantics. Only record types can be `unboxed`, and an unboxed record SHALL NOT contain itself." };
    /// `TYP-09`
    pub const TYP_09: Self = Self { id: "TYP-09", text: "Tuples `(T1, T2, ...)` are structural, fixed-length product types; 1-tuples are not distinct from `T1`." };
    /// `TYP-10`
    pub const TYP_10: Self = Self { id: "TYP-10", text: "Sum types are nominal and declared with `type Name[T] = | Variant1(...) | Variant2 { ... }`." };
    /// `TYP-11`
    pub const TYP_11: Self = Self { id: "TYP-11", text: "Variants MAY carry zero payload, positional fields, or labeled fields." };
    /// `TYP-40`
    pub const TYP_40: Self = Self { id: "TYP-40", text: "**Writing variants:** Where the expected type is known, a variant is written by name alone, both in patterns and in expressions: `match status { Open => ... }`. The same holds inside the module that declares it, if only one type there has a variant of that name. Elsewhere it is written with its type: `Status.Open`. Importing a type does not import its variants." };
    /// `TYP-12`
    pub const TYP_12: Self = Self { id: "TYP-12", text: "On the JS target, sum types SHALL compile to tagged discriminated unions (e.g., `{ tag: \"Variant\", ... }`) with matching `.d.ts` definitions for TypeScript interop." };
    /// `TYP-13`
    pub const TYP_13: Self = Self { id: "TYP-13", text: "Type aliases (`type Alias = ExistingType`) are transparent and interchangeable with their target; use `opaque type` per `[MOD-13]` for nominal abstraction." };
    /// `TYP-14`
    pub const TYP_14: Self = Self { id: "TYP-14", text: "Parametric polymorphism uses square brackets (`fn swap[A, B](pair: (A, B)) -> (B, A)`)." };
    /// `TYP-15`
    pub const TYP_15: Self = Self { id: "TYP-15", text: "Type inference is bidirectional Hindley-Milner: local `let` bindings, closures, and expressions are inferred without annotations." };
    /// `TYP-41`
    pub const TYP_41: Self = Self { id: "TYP-41", text: "A local `let` binding SHALL NOT be generic: a closure such as `|x| x` gets one concrete type from its uses. If a type cannot be determined, the compiler asks for an annotation. In a call, closures are checked after all other arguments, so `items.map(|item| item.price)` knows the type of `item`." };
    /// `TYP-16`
    pub const TYP_16: Self = Self { id: "TYP-16", text: "Top-level `fn` declarations SHALL specify explicit parameter types, return types, and effect clauses (omitting the effect clause denotes purity). Top-level `let` declarations SHALL specify an explicit type." };
    /// `TYP-17`
    pub const TYP_17: Self = Self { id: "TYP-17", text: "Implicit type conversions or numeric widening (e.g., `i32` to `i64`, `i64` to `f64`) are NOT permitted; conversions SHALL be explicit." };
    /// `TYP-18`
    pub const TYP_18: Self = Self { id: "TYP-18", text: "A typed hole (`?name`) unifies with the expected type in checking mode (or a fresh type variable in inference mode) and emits a non-fatal diagnostic reporting the expected type, active effects, and in-scope bindings." };
    /// `TYP-19`
    pub const TYP_19: Self = Self { id: "TYP-19", text: "Traits define ad-hoc polymorphic interfaces: `trait Eq { fn eq(local self, other: local Self) -> Bool }`. Standard traits that only read their arguments SHALL take them as `local`, so using them does not consume a `unique` value." };
    /// `TYP-20`
    pub const TYP_20: Self = Self { id: "TYP-20", text: "Generic type parameters MAY carry trait bounds: `fn dedup[T: Eq + Hash](xs: List[T]) -> List[T]`." };
    /// `TYP-21`
    pub const TYP_21: Self = Self { id: "TYP-21", text: "Trait implementations (`impl Trait for Type { ... }`) SHALL obey the **orphan rule** to preserve global coherence: either `Trait` or `Type` SHALL be defined in the current package." };
    /// `TYP-22`
    pub const TYP_22: Self = Self { id: "TYP-22", text: "Two implementations of the same trait SHALL NOT be able to apply to the same type. This includes generic ones: `impl[T] Show for List[T]` and `impl Show for List[i32]` conflict." };
    /// `TYP-23`
    pub const TYP_23: Self = Self { id: "TYP-23", text: "Operators call prelude traits: `+ - * / %` call `Add`, `Sub`, `Mul`, `Div`, and `Rem`; unary `-` calls `Neg`; `==` and `!=` call `Eq`; `<`, `<=`, `>`, and `>=` call `Ord`. Both operands SHALL have the same type. `&&`, `||`, and `!` work only on `Bool`." };
    /// `TYP-34`
    pub const TYP_34: Self = Self { id: "TYP-34", text: "**Associated types:** A trait MAY declare types that each implementation chooses. They are written `Self.Item` inside the trait and `I.Item` for a type parameter `I`. A bound MAY fix one: `fn total[I: Iter[Item = i32]](items: local I) -> i32`.\n```ml\ntrait Iter {\n  type Item\n  type State\n  fn start(local self) -> local Self.State\n  fn next(local self, state: local Self.State) -> local Option[(Self.Item, Self.State)]\n}\n```" };
    /// `TYP-35`
    pub const TYP_35: Self = Self { id: "TYP-35", text: "**Conditional implementations:** An implementation MAY put bounds on its type parameters: `impl[T: Eq] Eq for List[T] { ... }`. `deriving` adds these bounds automatically. Bounds apply only to type parameters, so looking for an implementation always ends." };
    /// `TYP-36`
    pub const TYP_36: Self = Self { id: "TYP-36", text: "**Required traits and default methods:** `trait Ord: Eq { ... }` requires every type that implements `Ord` to implement `Eq`. A trait function MAY have a body, which is used when an implementation leaves the function out." };
    /// `TYP-37`
    pub const TYP_37: Self = Self { id: "TYP-37", text: "**Functions without `self`:** A trait MAY contain functions without a `self` parameter. They are called on the type: `T.decode(input)`." };
    /// `TYP-38`
    pub const TYP_38: Self = Self { id: "TYP-38", text: "Traits SHALL NOT have type parameters of their own, and type parameters SHALL stand for complete types, not for generic types such as `List` without its argument. Both MAY be reconsidered after v1." };
    /// `TYP-24`
    pub const TYP_24: Self = Self { id: "TYP-24", text: "Types MAY automatically generate implementations for standard traits via `deriving (Eq, Ord, Hash, Debug, Encode, Decode)`. `Codec` is short for `Encode` and `Decode` together. `Arbitrary` (`[MOD-25]`) can be derived as well. `Display` is written by hand, because text for people cannot be generated, but an opaque type MAY forward it." };
    /// `TYP-25`
    pub const TYP_25: Self = Self { id: "TYP-25", text: "Deriving a trait on a record or sum type succeeds if and only if all of its field and payload types implement that trait. Derived `Ord` compares fields in declaration order, and variants by their position." };
    /// `TYP-26`
    pub const TYP_26: Self = Self { id: "TYP-26", text: "**JSON format:** `Encode` and `Decode` use this format, which SHALL be identical on all targets. Changing it is a breaking change to the language.\n\n| Type | JSON |\n|---|---|\n| `i8`–`i32`, `u8`–`u32`, `usize` | number |\n| `i64`, `u64` | string of decimal digits |\n| `f32`, `f64` | number, or one of the strings `\"NaN\"`, `\"Infinity\"`, `\"-Infinity\"` |\n| `Bool`, `String`, `Char` | boolean, string, string |\n| `Unit` | `null` |\n| Record | object with the field names |\n| Variant without payload | `{\"type\": \"Open\"}` |\n| Variant with labeled fields | `{\"type\": \"Placed\", \"id\": 1}` |\n| Variant with positional fields | `{\"type\": \"Paid\", \"values\": [1, 2]}` |\n| Tuple, `Array`, `List`, `Set` | array |\n| `Map` | object if the keys are `String`, otherwise an array of pairs |\n| `None` | `null` |\n| `Some(x)` | `x`, or `{\"some\": x}` if values of its type can themselves be `null` |\n\nA labeled field cannot be called `type`, because that is a keyword, so names never collide." };
    /// `TYP-42`
    pub const TYP_42: Self = Self { id: "TYP-42", text: "**Decoding limits:** Decoding SHALL limit nesting depth, 128 by default, and reject objects with duplicate field names. Errors SHALL say where in the input the problem is, such as `items[3].price`." };
    /// `TYP-39`
    pub const TYP_39: Self = Self { id: "TYP-39", text: "When decoding a record, a missing field of type `Option[T]` becomes `None`; any other missing field is an error. Fields that the type does not declare are ignored. Variants that the type does not declare are an error." };
    /// `TYP-27`
    pub const TYP_27: Self = Self { id: "TYP-27", text: "Opaque types MAY forward traits via `deriving (...)` per `[MOD-17]` without exposing their underlying representation. Decoding an opaque type always runs a validating function, per `[MOD-21]`." };
    /// `TYP-28`
    pub const TYP_28: Self = Self { id: "TYP-28", text: "`Option[T]` (`Some(T) | None`) replaces `null` across the entire language and standard library." };
    /// `TYP-29`
    pub const TYP_29: Self = Self { id: "TYP-29", text: "`Result[T, E]` (`Ok(T) | Err(E)`) represents recoverable failures as values." };
    /// `TYP-30`
    pub const TYP_30: Self = Self { id: "TYP-30", text: "Standard collections are immutable values. Their costs are part of their definition:\n\n| Type | Structure | Cheap operations |\n|---|---|---|\n| `Array[T]` | Contiguous memory. `[a, b]` creates one. | Reading by index; changing or appending when `unique` |\n| `Slice[T]` | A `local` view of part of an `Array` | Reading by index, taking a smaller slice |\n| `List[T]` | Linked list | Adding and removing at the front |\n| `Map[K, V]`, `Set[T]` | Balanced tree, where keys implement `Ord` | Finding, adding, and removing, all in logarithmic time |\n| `HashMap[K, V]`, `HashSet[T]` | Hash tree, where keys implement `Eq` and `Hash` | Finding, adding, and removing, in about constant time |\n\n`Map` and `Set` are iterated in key order, so results are the same on every run and target, and equal maps always behave the same." };
    /// `TYP-51`
    pub const TYP_51: Self = Self { id: "TYP-51", text: "**Hash collections:** `HashMap` and `HashSet`, in `std/hash`, are for large collections where finding a value has to be fast. Their internal order could differ between runs, so nothing SHALL reveal it: they do not implement `Iter`, `Encode`, or `Debug`, and have no `fold` or `first`. When the keys implement `Ord`, `to_map()` and `to_set()` give a sorted copy. The hash function MAY use a random start value, to protect servers from chosen keys that collide." };
    /// `TYP-31`
    pub const TYP_31: Self = Self { id: "TYP-31", text: "**Compiling generics:** Both targets SHALL give the same results, so this affects only speed and size.\n- On native targets, generic functions, generic types, and trait calls SHALL be fully monomorphized during Core-to-MIR lowering (`[ARC-14]`): each concrete type gets its own copy, including `unboxed` structs, with zero boxing overhead.\n- On JS, each generic function SHOULD be emitted once and shared by all types, to keep downloads small. The trait implementations it needs are passed as extra arguments. The compiler MAY make separate copies where that helps." };
    /// `TYP-32`
    pub const TYP_32: Self = Self { id: "TYP-32", text: "**No Polymorphic Recursion:** A generic function, type, or effect row SHALL NOT refer to itself with ever-growing type arguments, directly or through others. For example, `type Nested[T] = | End | More(T, Nested[(T, T)])` is a compile-time error, because it would need infinitely many copies." };
    /// `TYP-33`
    pub const TYP_33: Self = Self { id: "TYP-33", text: "**No Trait Objects in v1:** Dynamic trait dispatch (`dyn Trait`) is NOT included in v1; runtime polymorphism SHALL be expressed using closures or algebraic effects." };
    /// `TYP-43`
    pub const TYP_43: Self = Self { id: "TYP-43", text: "**Overflow:** Integer arithmetic whose result does not fit its type panics. The functions `wrapping_add`, `saturating_add`, and `checked_add` (which returns an `Option`), and their equivalents for the other operators, choose a different behavior." };
    /// `TYP-44`
    pub const TYP_44: Self = Self { id: "TYP-44", text: "**Division:** Integer `/` rounds toward zero, and the result of `%` has the sign of the left operand. Dividing by zero panics." };
    /// `TYP-45`
    pub const TYP_45: Self = Self { id: "TYP-45", text: "**`usize`:** Used for sizes and indices. It holds 0 to 2^53 - 1 on every target, so it is exact on JS and in JSON. Native targets are 64-bit only in v1." };
    /// `TYP-46`
    pub const TYP_46: Self = Self { id: "TYP-46", text: "**Conversions:** `to_i64()` and similar functions exist only where every value fits. Otherwise the function is `try_to_i32()` and returns an `Option`. Float to integer drops the fraction. Integer to float, where precision can be lost, is `round_to_f64()`." };
    /// `TYP-47`
    pub const TYP_47: Self = Self { id: "TYP-47", text: "**Floats:** Arithmetic follows IEEE 754. Comparison does not, so that `x == x` always holds and floats can be sorted and used as keys: `NaN` equals itself and is greater than every other number, and `-0.0` equals `0.0`. Functions such as `sin` MAY differ between targets in the last digits." };
    /// `TYP-48`
    pub const TYP_48: Self = Self { id: "TYP-48", text: "**Bits:** Bit operations are functions (`bit_and`, `bit_or`, `bit_xor`, `bit_not`, `shift_left`, `shift_right`). Shifting by the type's width or more panics." };
    /// `TYP-49`
    pub const TYP_49: Self = Self { id: "TYP-49", text: "`String` has no `len()` and cannot be indexed, because both are ambiguous for Unicode text. It offers `byte_len()`, `chars()`, and search and split functions. Strings are compared by Unicode scalar values, on JS as well." };
    /// `TYP-50`
    pub const TYP_50: Self = Self { id: "TYP-50", text: "`Display` produces text for people and `Debug` for developers. `Hash` feeds a value into a hasher that the caller provides, so it gives the same result for the same hasher." };
    /// `EFF-01`
    pub const EFF_01: Self = Self { id: "EFF-01", text: "An effect defines a named set of abstract operations:\n`effect Http { fn get(url: String) -> String }`" };
    /// `EFF-02`
    pub const EFF_02: Self = Self { id: "EFF-02", text: "Effects MAY be parameterized by types (e.g., `effect Fail[E] { fn raise(err: E) -> Never }`, `effect State[S] { fn get() -> S; fn put(s: S) -> Unit }`)." };
    /// `EFF-03`
    pub const EFF_03: Self = Self { id: "EFF-03", text: "Effect operations are invoked using qualified syntax (`Http.get(url)`); invoking an operation requires the corresponding effect to be present in the enclosing function's effect row. If the row contains several versions of the effect, such as `State[i32]` and `State[String]`, the argument and expected result types decide which one is meant; if they do not, it is a compile-time error." };
    /// `EFF-44`
    pub const EFF_44: Self = Self { id: "EFF-44", text: "**Operations that can fail:** An operation MAY declare `Fail` in its signature. No other effect is allowed there. The caller then needs `Fail[X]` in its own row and can handle the failure of that one call. In the handler's clause, `resume` takes a `Result`: `resume(Ok(value))` returns normally, and `resume(Err(error))` raises the error where the operation was called.\n```ml\neffect Db { fn query(query: Query) -> Array[Row] / {Fail[DbError]} }\n```\nWithout this, a clause could only stop everything inside the handler. One failed query would then end a whole server." };
    /// `EFF-04`
    pub const EFF_04: Self = Self { id: "EFF-04", text: "Every function type carries an effect row following `/`: `fn(A) -> B / {Eff1, Eff2}`." };
    /// `EFF-05`
    pub const EFF_05: Self = Self { id: "EFF-05", text: "Omitting `/ { ... }` denotes a **pure** function (empty effect row `/ {}`)." };
    /// `EFF-06`
    pub const EFF_06: Self = Self { id: "EFF-06", text: "A pure function SHALL NOT invoke any effect operation, perform ambient I/O, or call an effectful function unless all of its effects are locally handled inside the function body.\n- A pure function always gives the same result for the same arguments, except that it MAY panic or run forever.\n- The compiler MAY reorder, share, or skip pure calls only if the program's effects and panics stay the same and happen in the same order." };
    /// `EFF-07`
    pub const EFF_07: Self = Self { id: "EFF-07", text: "Effect rows are unordered sets: `/ {Http, Clock}` is equivalent to `/ {Clock, Http}`, and duplicate effects collapse. Type arguments are part of an effect's identity: `Fail[i32]` and `Fail[String]` are different effects, and a row MAY contain both." };
    /// `EFF-08`
    pub const EFF_08: Self = Self { id: "EFF-08", text: "Higher-order functions MAY be polymorphic over an effect row variable `E`. A row is written either as `E` alone or as `{Eff1, Eff2 | E}`, meaning the named effects plus whatever effects `E` stands for:\n```ml\nfn map[A, B, E](items: local List[A], f: local fn(local A) -> B / E) -> List[B] / E\nfn catch[T, X, E](f: local once fn() -> T / {Fail[X] | E}) -> Result[T, X] / E\n```\nAt most one row variable MAY appear in a row, and it SHALL come last, after `|`." };
    /// `EFF-09`
    pub const EFF_09: Self = Self { id: "EFF-09", text: "A function MAY be passed wherever a function with more effects is expected, because it simply does not use the extra ones. In particular, a pure function fits everywhere." };
    /// `EFF-10`
    pub const EFF_10: Self = Self { id: "EFF-10", text: "Effect row variables in local closures and function calls SHALL be inferred automatically by the type checker." };
    /// `EFF-37`
    pub const EFF_37: Self = Self { id: "EFF-37", text: "**Naming a set of effects:** `effect App = {Db, Clock, Log}` gives a row a name. In a row, `App` then stands for its members: `/ {App, Net}` means `/ {Db, Clock, Log, Net}`. Such a name cannot be handled or performed itself." };
    /// `EFF-38`
    pub const EFF_38: Self = Self { id: "EFF-38", text: "**Row parameters of types:** A type MAY have a row as a parameter, as in `type Step[E] = | Paused(once fn(Unit) -> Step[E] / E) | Done`. Each type parameter is either a type or a row, decided by how it is used; using it as both is a compile-time error. A row is passed in braces: `Step[{Net}]`." };
    /// `EFF-11`
    pub const EFF_11: Self = Self { id: "EFF-11", text: "A `handle` expression intercepts all operations of one or more effects within its body and removes those effects from the resulting effect row:\n```ml\nhandle expr {\n  Eff.op(arg) => resume(value)\n  return v    => v\n}\n```" };
    /// `EFF-12`
    pub const EFF_12: Self = Self { id: "EFF-12", text: "Inside a handler clause, `resume(val)` resumes the suspended computation from the operation site with `val` and evaluates to the final result of the handled block. The handler stays in place for the rest of the computation, so later operations reach it too. Operations performed by a clause itself go to the handlers further out." };
    /// `EFF-39`
    pub const EFF_39: Self = Self { id: "EFF-39", text: "A `handle` expression SHALL have exactly one clause for every operation of each effect it handles. A missing or repeated clause is a compile-time error." };
    /// `EFF-13`
    pub const EFF_13: Self = Self { id: "EFF-13", text: "A handler clause that finishes without calling or saving `resume` **stops** the handled computation: the rest of that computation never runs, its pending `defer` expressions run per `[EXP-33]`, and the `handle` expression then returns the clause's value (e.g., converting `Fail.raise(e)` into `Err(e)`). Any operation MAY be stopped by its handler. An operation that returns `Never` can only be stopped; calling `resume` in its clause is a compile-time error." };
    /// `EFF-14`
    pub const EFF_14: Self = Self { id: "EFF-14", text: "Continuations are strictly **one-shot**: `resume` is a `once` function per `[MODE-21]`, so calling it more than once in the same handler invocation is a compile-time error. Multi-shot continuations are NOT supported." };
    /// `EFF-15`
    pub const EFF_15: Self = Self { id: "EFF-15", text: "A handler clause whose final action is `resume(expr)` (tail-resumptive) SHALL be compiled without stack capture or heap-allocated continuations (evidence-passing direct call)." };
    /// `EFF-16`
    pub const EFF_16: Self = Self { id: "EFF-16", text: "A `handle` block MAY omit the `return v => v` clause; when omitted, the normal return value passes through unchanged." };
    /// `EFF-27`
    pub const EFF_27: Self = Self { id: "EFF-27", text: "**Saving `resume`:** A handler clause MAY save `resume` and finish, leaving the computation paused so it can be continued later. `resume` follows the closure rule `[MODE-20]`: if the handled computation or the handler's clauses use a `local` value or a `mut` variable from outside, `resume` cannot leave the block it belongs to. If they use none, it MAY be returned, stored, or sent anywhere a `once` function may go. This applies to every handler, including the standard `Async` scheduler.\n```ml\neffect Wait { fn wait() -> Unit }\ntype Step = | Paused(once fn(Unit) -> Step) | Done\n\nfn start(task: fn() -> Unit / {Wait}) -> Step {\n  handle task() {\n    Wait.wait() => Paused(resume)\n    return _    => Done\n  }\n}\n\nfn run(task: fn() -> Unit / {Wait}) -> Unit {\n  let mut step = start(task)\n  while let Paused(go) = step { step = go(()) }\n}\n```" };
    /// `EFF-28`
    pub const EFF_28: Self = Self { id: "EFF-28", text: "**Paused code that is never continued:** Because `resume` is `once`, it always has exactly one owner. When that owner goes away without calling it, the paused computation is stopped and its pending `defer` expressions run.\n- An owner goes away when its variable's block ends, when the variable is assigned a new value, or when the container holding it goes away.\n- At the end of a block, this is ordered with the block's deferred expressions per `[EXP-34]`, as if by a `defer` placed where the owning variable was declared.\n- The compiler determines these points statically, so timing is the same on native and JS.\n- Stopping may run cleanup that performs effects. Letting go of a `once` function whose type has effects therefore requires those effects to be allowed at that point. This includes `once` closures, because they may hold a paused computation. Ordinary functions never do, so libraries SHOULD prefer them for functions they store.\n- If the cleanup performs an operation whose handler saves `resume` again instead of calling it, the program panics." };
    /// `EFF-29`
    pub const EFF_29: Self = Self { id: "EFF-29", text: "**Handler clauses use up nothing from outside:** An operation clause runs once for every operation performed, and the `return` clause can run as well. A clause SHALL NOT consume a `unique` or `once` value declared outside the `handle` expression, unless that is a `mut` variable and the clause gives it a new value before it performs another operation, resumes, or finishes." };
    /// `EFF-30`
    pub const EFF_30: Self = Self { id: "EFF-30", text: "**Which handler catches an operation:** An operation goes to the nearest enclosing handler for exactly its effect, including type arguments. A handler only catches effects that the type of its body names:\n- Effects hidden in a row variable `E` pass through the handler, even if `E` turns out to stand for the same effect. To catch an effect of a function parameter, name it in the parameter's type, as in `{Fail[X] | E}`.\n- A handler for an effect that the type of its body does not name is a compile-time error.\n- If the body has several versions of the effect, the clause says which one it catches: `Fail[i32].raise(code) => ...`.\n- A function uses the handlers around the place where it is called, not where it was created. The same holds for a saved `resume`, apart from the handlers inside the paused computation itself.\n```ml\nfn attempt[T, E](f: local fn() -> T / E) -> Option[T] / E {\n  handle Some(f()) { Fail.raise(_) => None }   // error: the body does not name Fail\n}\nfn attempt_code[T, E](f: local fn() -> T / {Fail[i32] | E}) -> Option[T] / E {\n  handle Some(f()) { Fail.raise(_) => None }   // catches only the named Fail[i32]\n}\n```" };
    /// `EFF-17`
    pub const EFF_17: Self = Self { id: "EFF-17", text: "The standard prelude defines `effect Fail[E] { fn raise(err: E) -> Never }`." };
    /// `EFF-18`
    pub const EFF_18: Self = Self { id: "EFF-18", text: "`expr?`, where `expr` is a `Result[T, X]`, gives the value inside `Ok`, or calls `Fail.raise(error)` for an `Err`. This is its only meaning, also in functions that return a `Result`.\n- It requires `Fail[X]` in the effect row, with exactly the error type `X`. A row may list several, so errors need no conversion; use `map_err` to change one.\n- To do the same for an `Option`, use `option.or_fail(error)`." };
    /// `EFF-40`
    pub const EFF_40: Self = Self { id: "EFF-40", text: "**`Fail` or `Result`:** The standard library uses `Fail` for functions that can fail, and `Result` where a failure is kept as data: stored, sent, or collected. `Result.catch` converts in one direction and `?` in the other." };
    /// `EFF-19`
    pub const EFF_19: Self = Self { id: "EFF-19", text: "`Result.catch(|| expr)` handles `Fail[X]` locally and returns `Result[T, X]`, passing any other effects of `expr` through to the caller. Its signature is the `catch` example in `[EFF-08]`. If `expr` can raise several kinds of `Fail`, the expected result type decides which one is caught; if it is not known, the compiler asks for an annotation." };
    /// `EFF-20`
    pub const EFF_20: Self = Self { id: "EFF-20", text: "Concurrency is modeled via the standard `Async` effect rather than `async`/`await` keywords." };
    /// `EFF-21`
    pub const EFF_21: Self = Self { id: "EFF-21", text: "Child tasks SHALL be spawned inside an `Async.scope(|s| ...)` call; the scope SHALL NOT exit until all its tasks have completed or been cancelled. Cancelling a task stops it, and its pending `defer` expressions SHALL finish before the scope exits.\n```ml\nfn scope[T, E](body: local once fn(local Scope[E]) -> T / {Async | E}) -> T / {Async | E}\nfn spawn[T, E](scope: local Scope[E], task: once fn() -> T / {Async | E}) -> local Task[T] / {Async}\nfn start[E](scope: local Scope[E], task: once fn() -> Unit / {Async | E}) -> Unit / {Async}\nfn wait[T](task: local Task[T]) -> T / {Async}\n```\n`start` is `spawn` for a task whose result nobody needs.\nA task uses the handlers around `Async.scope`, not those around the `spawn` or `start` call, because it may outlive them." };
    /// `EFF-22`
    pub const EFF_22: Self = Self { id: "EFF-22", text: "Tasks that outlive every scope do not exist. Work that should run as long as the program does belongs in a scope in `main`." };
    /// `EFF-41`
    pub const EFF_41: Self = Self { id: "EFF-41", text: "**Timers:** `Async.sleep(duration)` waits. `Async.timeout(limit, body)` returns `Some(result)`, or cancels `body` and returns `None` when the time is up:\n```ml\nfn timeout[T, E](limit: Duration, body: local once fn() -> T / {Async | E}) -> Option[T] / {Async | E}\n```" };
    /// `EFF-23`
    pub const EFF_23: Self = Self { id: "EFF-23", text: "**Channels:** Tasks communicate through `Channel[T]` values, created for a scope with a fixed capacity:\n```ml\nfn channel[once T, E](scope: local Scope[E], capacity: usize) -> Channel[T] / {Async}\nfn send[once T](channel: Channel[T], value: T) -> Result[Unit, Closed] / {Async}\nfn receive[once T](channel: Channel[T]) -> Option[T] / {Async}\nfn close[once T](channel: Channel[T]) -> Unit / {Async}\n```\n- `send` waits while the channel is full. Values arrive in the order they were sent, and each goes to one receiver.\n- After `close`, `send` returns `Err(Closed)`, and `receive` returns the remaining values and then `None`.\n- When its scope exits, a channel is closed and emptied.\n- What can be sent is defined in `[MODE-27]`." };
    /// `EFF-42`
    pub const EFF_42: Self = Self { id: "EFF-42", text: "**Replies:** `Async.reply()` returns a pair: a `once` function that sends one value, and an `Answer[T]` to wait on. If the function goes away without being called (`[EFF-28]`), waiting returns `None`. An actor can therefore never leave its caller waiting by forgetting to reply.\n```ml\ntype Message = | Balance(once fn(Money) -> Unit / {Async}) | Deposit(Money)\n\nlet (reply, answer) = Async.reply()\naccount.send(Balance(reply))?\nlet balance = answer.wait()\n```" };
    /// `EFF-43`
    pub const EFF_43: Self = Self { id: "EFF-43", text: "**Deadlock:** If every task in the program is waiting for another task, and no timer or outside event can wake one, the program panics with a list of what each task is waiting for." };
    /// `EFF-24`
    pub const EFF_24: Self = Self { id: "EFF-24", text: "Because `Async` is a standard effect, test suites MAY install a deterministic single-threaded scheduler handler to test concurrent and actor-style code without wall-clock flakiness." };
    /// `EFF-31`
    pub const EFF_31: Self = Self { id: "EFF-31", text: "**What a task may capture:** The function passed to `spawn` or `start` is a `once` function and SHALL NOT be `local`. A task therefore cannot use `mut` variables or `local` values from outside. A captured `unique` value moves into the task. Tasks share results by returning them or through a `Channel`.\n```ml\nlet mut total = 0\nAsync.scope(|s| {\n  s.start(|| { total = total + 1 })   // error: total is a mut variable from outside\n})\n```" };
    /// `EFF-32`
    pub const EFF_32: Self = Self { id: "EFF-32", text: "**Tasks run in parallel:** On native targets, tasks MAY run at the same time on different cores. Programs SHALL NOT rely on the order in which tasks make progress, except where a channel or `wait` fixes it. On JS, tasks take turns on one thread. The same compile-time rules apply on every target." };
    /// `EFF-33`
    pub const EFF_33: Self = Self { id: "EFF-33", text: "**Variables used by handlers:** Tasks on different cores can reach the same handler. If an operation clause uses a `mut` variable from outside the `handle` expression:\n- The handled computation SHALL NOT use that variable, directly or through a closure that shares it. When the compiler cannot tell, it SHALL reject the program. The `return` clause and code after the `handle` expression MAY use it.\n- The handler deals with one operation at a time. Its turn lasts until the clause calls `resume`, finishes, or waits. Handlers that use no outside `mut` variable have no such limit.\n```ml\nlet mut count = 0\nhandle work() {\n  Counter.inc() => { count = count + 1; resume(()) }\n}\nConsole.print(\"${count}\")   // fine: work has finished\n```" };
    /// `EFF-34`
    pub const EFF_34: Self = Self { id: "EFF-34", text: "**Handlers that pause:** A handler outside a scope can answer or stop a task inside it, but cannot pause it, because the other tasks keep running. Therefore, if a clause saves `resume` or does anything after calling it, the effect row of the handled computation SHALL NOT contain `Async` or a row variable. Handlers for `Async` itself, such as a test scheduler, are exempt." };
    /// `EFF-35`
    pub const EFF_35: Self = Self { id: "EFF-35", text: "**When a task fails:** If a handler outside the scope stops a task, for example because the task raised a `Fail`, it stops the whole computation it handles:\n- Every other task in the scope is cancelled. Once all of them have run their pending `defer` expressions, the code around the scope is stopped too, and the `handle` expression returns the clause's value.\n- If several tasks cause a stop, the first clause to finish decides the value, and the others are discarded.\n- To keep one task's failure from affecting the others, handle it inside the task, e.g. with `Result.catch`." };
    /// `EFF-36`
    pub const EFF_36: Self = Self { id: "EFF-36", text: "**When cancellation takes effect:** A waiting task is cancelled immediately. A running task is cancelled at its next `Async` operation, or when it performs an operation on a handler that has already stopped. Long computations can call `Async.check()` to allow cancellation. `[EXP-36]` still protects deferred expressions." };
    /// `EFF-25`
    pub const EFF_25: Self = Self { id: "EFF-25", text: "On native targets, tail-resumptive handlers compile via evidence passing; non-tail-resumptive and `Async` handlers execute on lightweight fibers/segmented stacks. Fibers are spread over a pool of threads, one per core by default. Values that several tasks can reach SHALL use thread-safe reference counts; other values SHOULD use ordinary ones." };
    /// `EFF-26`
    pub const EFF_26: Self = Self { id: "EFF-26", text: "On the JS target, clauses that end in `resume(x)` become direct calls. Only functions that can be paused are compiled differently, to generators that the runtime drives; all others remain ordinary JS functions. None of this is visible in Asterion source." };
    /// `MODE-01`
    pub const MODE_01: Self = Self { id: "MODE-01", text: "Modes qualify bindings, parameters, and return values without splitting the type hierarchy:\n- **Locality:** `global` (default) vs. `local`\n- **Uniqueness:** `aliased` (default) vs. `unique`\n- **Call count** (function values only): callable any number of times (default) vs. `once`" };
    /// `MODE-02`
    pub const MODE_02: Self = Self { id: "MODE-02", text: "Unannotated bindings and parameters default to `(global, aliased)`, and unannotated function types may be called any number of times. Everyday application code requires zero mode annotations." };
    /// `MODE-03`
    pub const MODE_03: Self = Self { id: "MODE-03", text: "Modes are checked statically at compile time and carry zero runtime representation overhead." };
    /// `MODE-36`
    pub const MODE_36: Self = Self { id: "MODE-36", text: "**Where modes are written:** Modes can be written on parameters, results, and the types of variables. `unique` and `once` can also be written on fields, variant payloads, and type arguments; `local` cannot, because a container is `local` as a whole. A `unique` field can be moved out only if the record that holds it is itself `unique`." };
    /// `MODE-04`
    pub const MODE_04: Self = Self { id: "MODE-04", text: "A `local` value SHALL NOT escape the lexical region (stack frame or block) in which it is allocated." };
    /// `MODE-05`
    pub const MODE_05: Self = Self { id: "MODE-05", text: "A `local` value SHALL NOT be returned from its defining region, stored in a `global` record/ADT/cell, captured by a `global` closure, or sent across a `Channel`. It MAY be stored in a variable or a `local` container only if the value's block lasts at least as long as that variable or container. Anything taken out of a `local` container is `local` to the same block." };
    /// `MODE-06`
    pub const MODE_06: Self = Self { id: "MODE-06", text: "A `local` value MAY be passed to functions whose parameter is annotated `local`; the callee is guaranteed not to retain a reference after returning, except in its return value. A function MAY return a value that holds its `local` arguments if its return type is marked `local`:\n```ml\nfn push[once T](queue: local Queue[T], item: local T) -> local Queue[T]\n```\n- At each call, the result may live as long as the shortest-lived `local` argument. If no argument was `local`, the result is an ordinary value, so one `push` serves both cases.\n- A function still SHALL NOT return `local` values from its own block." };
    /// `MODE-07`
    pub const MODE_07: Self = Self { id: "MODE-07", text: "On native targets, `local` allocations MAY be placed directly on the call stack (or region arena) with deterministic frame-exit deallocation." };
    /// `MODE-08`
    pub const MODE_08: Self = Self { id: "MODE-08", text: "A `unique` value guarantees that the current binding holds the sole live reference to that value at runtime." };
    /// `MODE-09`
    pub const MODE_09: Self = Self { id: "MODE-09", text: "Using a `unique` binding by value consumes it, unless it is only borrowed per `[MODE-33]`; any subsequent use of the same binding in the same control-flow path is a compile-time error. Assigning a new value to a consumed `mut` binding makes it usable again." };
    /// `MODE-10`
    pub const MODE_10: Self = Self { id: "MODE-10", text: "A `mut` variable holding a `unique` value is changed in place by assignment (`[EXP-07]`), and `{ value with ... }` reuses its memory on native targets." };
    /// `MODE-38`
    pub const MODE_38: Self = Self { id: "MODE-38", text: "**`unique` by inference:** A local variable without a mode annotation is treated as `unique` from the moment it receives a new value, such as a literal or a `unique` result, until the value is shared. This only makes changes cheaper; it never causes an error. The compiler SHALL warn when an assignment to an element inside a loop has to copy the whole array." };
    /// `MODE-11`
    pub const MODE_11: Self = Self { id: "MODE-11", text: "A `unique` value MAY be silently dropped (affine semantics) if not consumed before scope exit or early return." };
    /// `MODE-33`
    pub const MODE_33: Self = Self { id: "MODE-33", text: "**Borrowing:** Some uses of a `unique` binding only read it. They do not consume it, and it stays `unique` afterwards:\n- Passing it to a parameter marked `local`. For the length of the call, neither the called function nor any other argument may change or consume it.\n- Reading a field or element. An ordinary field gives an ordinary value. A field whose type is `unique` is borrowed in the same way.\n```ml\n// len takes `local Array[T]`, and sort takes `unique Array[T]`\nlet n = numbers.len()         // borrows: numbers is still usable\nlet sorted = numbers.sort()   // consumes numbers\n```" };
    /// `MODE-34`
    pub const MODE_34: Self = Self { id: "MODE-34", text: "**Borrows that last longer:** If a call returns a `local` value that may hold the borrowed value (`[MODE-06]`), such as a `Slice`, the original SHALL NOT be changed or consumed until the block of the variable holding the result ends. Without a variable, the borrow ends with the statement. A part of the result whose declared type is just a type parameter, as in `fn first[T](items: local Array[T]) -> local Option[T]`, is an element rather than the borrowed value; it is an ordinary value unless `T` is itself `unique`." };
    /// `MODE-35`
    pub const MODE_35: Self = Self { id: "MODE-35", text: "**Borrowing in closures:** A closure that only borrows a captured `unique` value is `local`, not `once`, and the value SHALL NOT be consumed until the closure's block ends. Where a closure that is not `local` is required, as for `spawn`, the value moves into the closure when the closure is created." };
    /// `MODE-37`
    pub const MODE_37: Self = Self { id: "MODE-37", text: "**Matching:** `match` on a `unique` value follows `[MODE-33]`: testing it and binding its ordinary parts only borrows it. A pattern that binds a `unique` or `once` part takes that part out and consumes the whole value. This happens only once the arm is chosen, so a guard that fails leaves the value untouched for the next arm; the guard itself can only borrow such parts." };
    /// `MODE-39`
    pub const MODE_39: Self = Self { id: "MODE-39", text: "**Copying out:** `copy(value)` makes an ordinary copy of a `local` value, for code that needs to keep it. The type SHALL NOT contain functions or `unique` parts." };
    /// `MODE-17`
    pub const MODE_17: Self = Self { id: "MODE-17", text: "Mode subtyping permits safe weakening:\n- `global` <: `local` (a heap value can be passed where a `local` parameter is expected).\n- `unique` <: `aliased` (a unique value can be consumed and frozen into a shared immutable value). This SHALL NOT remove a `once` restriction.\n- An ordinary function MAY be passed where a `once` function is expected. A `once` function SHALL NOT be used where an ordinary function is expected." };
    /// `MODE-18`
    pub const MODE_18: Self = Self { id: "MODE-18", text: "**Mode crossing:** Pure, immutable primitive scalar types (`i8`–`i64`, `u8`–`u64`, `usize`, `f32`, `f64`, `Bool`, `Char`, `Unit`) and `unboxed` records containing only mode-crossing fields cross `local` and `unique` boundaries freely (copied by value)." };
    /// `MODE-20`
    pub const MODE_20: Self = Self { id: "MODE-20", text: "A closure that captures a `local` binding is itself `local` and SHALL NOT escape the captured binding's region. A closure that uses a `mut` variable from outside shares that variable rather than copying it, so it is also `local` to the variable's block. To keep the current value instead, copy it first: `let now = total`." };
    /// `MODE-21`
    pub const MODE_21: Self = Self { id: "MODE-21", text: "**Call-once functions:** A closure that consumes a captured `unique` value, or calls or passes on a captured `once` function, is itself `once`: it SHALL be called at most once.\n- The compiler infers this for closures. It is written only in types, e.g. `fn run(f: once fn() -> Unit)`.\n- Calling, passing, or storing a `once` function uses it up; any later use of the same binding is a compile-time error, as in `[MODE-09]`.\n- A value that contains a `once` function follows the same rule, so it cannot be shared to get a second call.\n```ml\nlet send = || consume(buffer)   // buffer is unique, so send is once\nsend()\nsend()                          // error: send was already used\n```" };
    /// `MODE-22`
    pub const MODE_22: Self = Self { id: "MODE-22", text: "Standard higher-order functions (e.g., `Option.map`, `Result.map`) that do not keep their callback SHALL accept it as `local`, so callbacks may use `local` values and `mut` variables and do not force heap allocation." };
    /// `MODE-40`
    pub const MODE_40: Self = Self { id: "MODE-40", text: "**`local` in callbacks:** In a signature such as `fn each[T, E](items: local List[T], f: local fn(local T) -> Unit / E) -> Unit / E`, the callback receives elements of `items`. They are `local` only if `items` is. Called with an ordinary list, the callback receives ordinary values. For a borrowed `unique` argument, `[MODE-34]` decides in the same way. In general:\n- If the type of the callback's parameter is just a type parameter, such as `T`, its `local` applies only if another argument of the call is `local`. The function cannot make a `T` itself, so the value must come from its arguments. Callbacks count for this only if they return a `local` value.\n- If it is any other type, its `local` always applies, because the function may have made the value itself:\n```ml\n// fn transaction[T, E](body: local once fn(local Tx) -> T / E) -> T / {Db | E}\nlet order = transaction(|tx| tx.load(id))   // fine\nlet kept = transaction(|tx| tx)             // error: tx is local to the transaction\n```" };
    /// `MODE-32`
    pub const MODE_32: Self = Self { id: "MODE-32", text: "**Containers of `once` values:** A type parameter accepts types that contain `once` functions only if it is written `[once T]`. The body is then checked as if every `T` can be used only once, so it cannot copy one. `Option`, `Result`, and the standard containers SHALL be declared this way." };
    /// `MODE-25`
    pub const MODE_25: Self = Self { id: "MODE-25", text: "**Scoped resource helpers:** Libraries that expose resources needing cleanup (e.g., database transactions, file handles) SHOULD provide a scoped helper that passes the resource as a `local` value, so it cannot outlive the helper, and releases it with `defer` per `[EXP-32]`:\n```ml\nfn transaction[T, E](body: local once fn(local Tx) -> T / E) -> T / {Db | E} {\n  let tx = Db.begin()\n  defer tx.rollback_if_open()\n  let result = body(tx)\n  tx.commit()\n  result\n}\n```" };
    /// `MODE-26`
    pub const MODE_26: Self = Self { id: "MODE-26", text: "**`panic`:** A `panic` signals a bug and cannot be caught. A panic in any task ends the whole program, per `[PRG-05]`. Pending `defer` expressions are NOT guaranteed to run." };
    /// `MODE-27`
    pub const MODE_27: Self = Self { id: "MODE-27", text: "Values sent across a `Channel[T]` SHALL be `global` and either immutable (`aliased`) or transferred by `unique` ownership; a `once` function is transferred the same way; sending a `local` value across a channel is a compile-time error." };
    /// `MODE-28`
    pub const MODE_28: Self = Self { id: "MODE-28", text: "On the JS target, `local`, `unique`, and `once` are statically enforced identically to native targets, then erased to standard JS values at codegen (preserving identical compile-time guarantees across both targets)." };
    /// `MODE-29`
    pub const MODE_29: Self = Self { id: "MODE-29", text: "**No Reference Cycles:** Values are immutable or have a single owner, and closures that share a `mut` variable cannot be stored beyond its block (`[MODE-20]`), so values SHALL NOT form reference cycles on the heap. Channels are the one exception, since a channel can be sent through itself; emptying them when their scope exits (`[EFF-23]`) breaks such cycles." };
    /// `MODE-30`
    pub const MODE_30: Self = Self { id: "MODE-30", text: "**Closure Acyclicity:** Top-level `fn` definitions compile to static code pointers and cannot form closure cycles; local mutually recursive closures are NOT permitted in v1 (closures SHALL NOT form strong reference cycles)." };
    /// `MODE-31`
    pub const MODE_31: Self = Self { id: "MODE-31", text: "**Cyclic Graphs:** Cyclic graph structures SHALL be represented via arena/index-based patterns (e.g., `unique Array[Node]` with an opaque `NodeId`) or adjacency maps rather than cyclic pointers." };
    /// `EXP-01`
    pub const EXP_01: Self = Self { id: "EXP-01", text: "Asterion is expression-oriented: blocks, `if`/`else`, `match`, and `handle` evaluate to a value." };
    /// `EXP-02`
    pub const EXP_02: Self = Self { id: "EXP-02", text: "A block `{ stmt1; stmt2; expr }` evaluates each statement in order and yields the value of its final expression; if the block ends with a statement or is empty (`{}`), it yields `()` (`Unit`). A separator after the final expression changes nothing." };
    /// `EXP-45`
    pub const EXP_45: Self = Self { id: "EXP-45", text: "**No ignored results:** An expression used as a statement, other than the final one, SHALL have type `Unit` or `Never`. To discard a value on purpose, write `let _ = expr`. A forgotten `Result` is therefore a compile-time error." };
    /// `EXP-03`
    pub const EXP_03: Self = Self { id: "EXP-03", text: "Evaluation order is strictly left-to-right for function arguments, tuple elements, record fields, binary operands, and pipeline stages." };
    /// `EXP-04`
    pub const EXP_04: Self = Self { id: "EXP-04", text: "`let pattern = expr` introduces immutable bindings scoped to the enclosing block; irrefutable patterns (identifiers, tuples, records, single-variant ADTs) are permitted directly." };
    /// `EXP-05`
    pub const EXP_05: Self = Self { id: "EXP-05", text: "`let mut ident = expr` introduces a locally mutable binding; `mut` is restricted to local bindings and `unique` parameters per `[MODE-10]` and SHALL NOT appear on module-level bindings." };
    /// `EXP-06`
    pub const EXP_06: Self = Self { id: "EXP-06", text: "Shadowing an existing local binding in the same or inner scope with a new `let` is permitted." };
    /// `EXP-07`
    pub const EXP_07: Self = Self { id: "EXP-07", text: "Assignment has type `Unit` and requires its leftmost variable to be declared `mut`. `[GRM-10]` defines where it may appear.\n- `x = v` replaces the value of `x`.\n- `x.f = v` means `x = { x with f: v }`, and `x[i] = v` replaces `x` with an array that has `v` at index `i`. Other holders of the old value SHALL NOT see the change. The update happens in place when `x` is `unique`, per `[MODE-10]`." };
    /// `EXP-08`
    pub const EXP_08: Self = Self { id: "EXP-08", text: "Function parameters MAY be called positionally or by label (`transfer(from: a, to: b, amount: 100)`); once a labeled argument is used in a call, all subsequent arguments in that call SHALL be labeled. Every parameter SHALL be given exactly once. There are no default values, and a function name cannot be overloaded. Renaming a parameter of a `pub` function is a breaking change." };
    /// `EXP-09`
    pub const EXP_09: Self = Self { id: "EXP-09", text: "Shorthand punning is permitted when the variable name matches the parameter label (`transfer(from:, to:, amount:)`)." };
    /// `EXP-10`
    pub const EXP_10: Self = Self { id: "EXP-10", text: "The pipeline operator `lhs |> f(args...)` desugars to passing `lhs` as the first unlabeled argument of `f` (`f(lhs, args...)`)." };
    /// `EXP-11`
    pub const EXP_11: Self = Self { id: "EXP-11", text: "A placeholder `_` MAY be used in a pipeline stage to position `lhs` in a non-first or labeled argument slot (`x |> clamp(_, min: 0, max: 10)`)." };
    /// `EXP-12`
    pub const EXP_12: Self = Self { id: "EXP-12", text: "`match scrutinee { pat1 => expr1, pat2 => expr2 }` evaluates arms top-to-bottom and executes the first matching arm." };
    /// `EXP-13`
    pub const EXP_13: Self = Self { id: "EXP-13", text: "Supported patterns:\n- Literals (`0`, `\"ok\"`, `true`, `'a'`), wildcards (`_`), and variable bindings (`x`).\n- Tuples `(p1, p2)` and records `{ field1: p1, field2, .. }` (`..` ignores remaining fields).\n- ADT variants (`Some(x)`, `Err(NotFound)`).\n- Or-patterns (`Pending | Retrying => ...`); every alternative in an or-pattern SHALL bind the exact same set of variable names with identical types and modes.\n- As-patterns (`x @ Some(_)`), binding the whole matched value alongside inner destructuring." };
    /// `EXP-14`
    pub const EXP_14: Self = Self { id: "EXP-14", text: "Arms MAY carry boolean guards (`pat if cond => expr`). Guards SHALL be pure and SHALL NOT consume `unique` or `once` values." };
    /// `EXP-15`
    pub const EXP_15: Self = Self { id: "EXP-15", text: "Every `match` expression SHALL be statically checked for **exhaustiveness** (all reachable values covered) and **redundancy** (unreachable arms emit a warning)." };
    /// `EXP-16`
    pub const EXP_16: Self = Self { id: "EXP-16", text: "Guarded arms (`if cond`) are NOT assumed exhaustive by the compiler unless an unguarded fallback covers the remaining cases." };
    /// `EXP-17`
    pub const EXP_17: Self = Self { id: "EXP-17", text: "`if cond { a } else { b }` requires `cond: Bool` and unifies the types of both branches; it desugars to `match cond { true => a, false => b }`." };
    /// `EXP-18`
    pub const EXP_18: Self = Self { id: "EXP-18", text: "`if cond { a }` without an `else` branch requires `a: Unit` and evaluates to `()`." };
    /// `EXP-46`
    pub const EXP_46: Self = Self { id: "EXP-46", text: "`if let pat = expr { a } else { b }` runs `a` when the pattern matches, with its variables bound, and otherwise `b`. It desugars to a `match`, and `[EXP-18]` applies when `else` is missing." };
    /// `EXP-47`
    pub const EXP_47: Self = Self { id: "EXP-47", text: "`&&` and `||` evaluate the right side only when the left side does not decide the result." };
    /// `EXP-19`
    pub const EXP_19: Self = Self { id: "EXP-19", text: "`for pat in items { body }` iterates over any type implementing the `Iter` trait `[TYP-34]`; `body` has type `Unit`. It borrows `items` for the length of the loop. `a..b` and `a..=b` create a `Range` of integers, without and with the upper end; if the start is greater than the end, the range is empty." };
    /// `EXP-20`
    pub const EXP_20: Self = Self { id: "EXP-20", text: "`while cond { body }` and `while let pat = expr { body }` repeat while the condition or pattern holds; `body` has type `Unit`." };
    /// `EXP-21`
    pub const EXP_21: Self = Self { id: "EXP-21", text: "`break` exits the innermost enclosing loop; `continue` advances to the next iteration; both have type `Never` and run pending `defer` expressions per `[EXP-33]`." };
    /// `EXP-22`
    pub const EXP_22: Self = Self { id: "EXP-22", text: "`return expr` exits the enclosing function or closure immediately (type `Never`) and runs pending `defer` expressions per `[EXP-33]`. `return expr` can leave a `handle` body, but `return`, `break`, and `continue` SHALL NOT leave a handler clause, because the clause may run on behalf of another task. `break` and `continue` SHALL NOT leave a closure." };
    /// `EXP-23`
    pub const EXP_23: Self = Self { id: "EXP-23", text: "`{ base with f1: v1, f2: v2 }` constructs a new record of the same type as `base`, overriding only the specified fields; all specified fields SHALL exist on the record type and match their declared types." };
    /// `EXP-24`
    pub const EXP_24: Self = Self { id: "EXP-24", text: "If `base` is `unique` and consumed by the update, the native backend SHALL reuse `base`'s allocation in place per `[MODE-10]`." };
    /// `EXP-25`
    pub const EXP_25: Self = Self { id: "EXP-25", text: "Tuple elements are accessed by zero-based index (`pair.0`, `pair.1`)." };
    /// `EXP-26`
    pub const EXP_26: Self = Self { id: "EXP-26", text: "Closures use pipe syntax: `|x, y| x + y` or `|x: i32| -> i32 { ... }`." };
    /// `EXP-27`
    pub const EXP_27: Self = Self { id: "EXP-27", text: "Closure parameter types, return types, effect rows, and modes (`local`, `unique`, `once`) are inferred from context and captured bindings per `[MODE-20]`–`[MODE-21]`." };
    /// `EXP-28`
    pub const EXP_28: Self = Self { id: "EXP-28", text: "Plain interpolated strings (`\"Hello, ${name}!\"`) require each interpolated expression to implement `Display`, and evaluate to `String`." };
    /// `EXP-29`
    pub const EXP_29: Self = Self { id: "EXP-29", text: "A tagged template calls the function named by its tag with two arguments: an `Array[String]` of the static fragments and an `Array[V]` of the interpolated values, where the function's second parameter determines `V`. If the module that defines `V` has a function `embed`, each value is passed through `V.embed` first, so values of different types can be mixed. There is always one more fragment than there are values. The two SHALL NOT be joined before the call.\n```ml\nsql\"select * from users where id = ${id}\"\n// calls sql([\"select * from users where id = \", \"\"], [SqlValue.embed(id)])\n\n// in the module that defines SqlValue\npub fn embed[T: ToSql](value: T) -> SqlValue { value.to_sql() }\n```" };
    /// `EXP-30`
    pub const EXP_30: Self = Self { id: "EXP-30", text: "**Self-Tail-Calls:** Direct self-recursive calls in tail position SHALL execute in constant stack space on both Native and JS targets (on JS, self-tail-calls lower directly to `while (true)` loops without trampolines)." };
    /// `EXP-31`
    pub const EXP_31: Self = Self { id: "EXP-31", text: "**General & Mutual Tail Calls:** General and mutually recursive tail calls SHALL execute in constant stack space on Native targets (via Cranelift/LLVM tail-call conventions); general/mutual tail-call optimization is NOT guaranteed on the JS target in v1." };
    /// `EXP-43`
    pub const EXP_43: Self = Self { id: "EXP-43", text: "**Tail calls and `local`:** A call is not a tail call if it is passed a `local` value that belongs to the calling function, or anything that holds one, because the caller's memory must stay until the call returns. `local` values the function itself received as arguments are fine." };
    /// `EXP-44`
    pub const EXP_44: Self = Self { id: "EXP-44", text: "The compiler SHALL warn when a function calls itself in tail position but `[EXP-38]` or `[EXP-43]` prevents a tail call, since the recursion then uses stack space." };
    /// `EXP-48`
    pub const EXP_48: Self = Self { id: "EXP-48", text: "Running out of stack or memory is a `panic`, never undefined behavior. Native stacks grow as needed, up to a documented limit." };
    /// `EXP-32`
    pub const EXP_32: Self = Self { id: "EXP-32", text: "`defer expr` is a statement that schedules `expr`, of type `Unit`, to run when the enclosing block ends. It takes effect only once execution reaches it.\n```ml\nlet tx = Db.begin()\ndefer tx.rollback_if_open()\nlet user = find_user(id)   // if this fails, the rollback still runs\ntx.commit()\n```" };
    /// `EXP-33`
    pub const EXP_33: Self = Self { id: "EXP-33", text: "Deferred expressions SHALL run however the block ends: normally, through `return`, `break`, `continue`, or `?`, because a handler stopped it per `[EFF-13]`, or because its fiber was cancelled. `panic` is the only exception, per `[MODE-26]`." };
    /// `EXP-34`
    pub const EXP_34: Self = Self { id: "EXP-34", text: "Deferred expressions in a block run in reverse order, last declared first, after the block's result has been computed. In a loop body they run at the end of each iteration." };
    /// `EXP-35`
    pub const EXP_35: Self = Self { id: "EXP-35", text: "A deferred expression runs with the same effect handlers in scope as its block, and its effects count toward the enclosing function's effect row." };
    /// `EXP-36`
    pub const EXP_36: Self = Self { id: "EXP-36", text: "A deferred expression SHALL NOT fail outward:\n- An operation returning `Never` (e.g., `Fail.raise`) SHALL be handled inside the deferred expression; otherwise it is a compile-time error.\n- `return`, `break`, `continue`, and `?` SHALL NOT exit the deferred expression.\n- If a handler outside the deferred expression stops any other operation it performs, the program panics.\n- Cancellation is held back until the deferred expression finishes." };
    /// `EXP-37`
    pub const EXP_37: Self = Self { id: "EXP-37", text: "A deferred expression counts as a use at the end of its block: a `unique` or `once` binding it mentions SHALL NOT be consumed earlier in the block." };
    /// `EXP-38`
    pub const EXP_38: Self = Self { id: "EXP-38", text: "A call made while its function has pending deferred expressions is not a tail call, so `[EXP-30]` and `[EXP-31]` do not apply to it." };
    /// `EXP-39`
    pub const EXP_39: Self = Self { id: "EXP-39", text: "`value.name(args)` calls the function `name` from the module that defines the type of `value`, passing `value` as the first argument. If that module has no visible function `name`, it calls the trait method `name` implemented for the type. If several traits offer one, the call is a compile-time error; write `Trait.name(value, args)` instead. `tx.commit()` and `Tx.commit(tx)` are therefore the same call.\n- The type of `value` SHALL be known at that point; otherwise the compiler asks for an annotation.\n- The module does not need to be imported." };
    /// `EXP-40`
    pub const EXP_40: Self = Self { id: "EXP-40", text: "`Type.name(args)` calls the function `name` from the module that defines `Type`. `Effect.name(args)` performs an effect operation; if the effect has no operation `name`, it calls the function `name` from the module that defines the effect, such as `Async.scope`." };
    /// `EXP-41`
    pub const EXP_41: Self = Self { id: "EXP-41", text: "To call a function stored in a record field, put the field access in parentheses: `(button.on_click)(event)`." };
    /// `EXP-42`
    pub const EXP_42: Self = Self { id: "EXP-42", text: "`items[i]` reads the element at index `i` of an `Array` or `Slice`, where `i: usize`. An index out of range is a `panic`. `items.get(i)` returns an `Option` instead." };
    /// `FFI-01`
    pub const FFI_01: Self = Self { id: "FFI-01", text: "Foreign functions are declared inside target-tagged `extern` blocks:\n```ml\nextern \"c\" {\n  fn sqlite3_open(path: CStr, db: Ptr[Ptr[SqliteDb]]) -> i32 / {IO}\n}\n\nextern \"js\" from \"date-fns\" {\n  fn format(date: JsValue, fmt: String) -> String / {}\n}\n```" };
    /// `FFI-02`
    pub const FFI_02: Self = Self { id: "FFI-02", text: "Every `extern` declaration SHALL specify explicit parameter types, return type, and effect row. Leaving out the row is a compile-time error." };
    /// `FFI-03`
    pub const FFI_03: Self = Self { id: "FFI-03", text: "The empty row `/ {}` claims that a foreign function is pure (e.g., deterministic math or formatting). The compiler trusts this claim and cannot verify it." };
    /// `FFI-22`
    pub const FFI_22: Self = Self { id: "FFI-22", text: "The effect row of an `extern` declaration MAY contain only `IO` (`[PRG-08]`), `Async` (`[FFI-12]`), and `Fail` (`[FFI-07]`). Foreign code cannot perform an application's own effects; a handler function connects the two, per `[PRG-09]`." };
    /// `FFI-04`
    pub const FFI_04: Self = Self { id: "FFI-04", text: "An `extern` function is called like any other function, so calling one with effects requires those effects in the caller's row." };
    /// `FFI-05`
    pub const FFI_05: Self = Self { id: "FFI-05", text: "Raw `null` and `undefined` (JS) or null pointers (C) SHALL NOT enter Asterion value space untyped." };
    /// `FFI-06`
    pub const FFI_06: Self = Self { id: "FFI-06", text: "On the JS target, an `extern \"js\"` return type of `Option[T]` SHALL automatically map JS `null` and `undefined` to `None`, and any other value to `Some(v)`." };
    /// `FFI-07`
    pub const FFI_07: Self = Self { id: "FFI-07", text: "On the JS target, an `extern \"js\"` function returning `Result[T, JsError]` (or declaring `/ {Fail[JsError]}`) SHALL turn thrown exceptions and rejected promises into `Err(JsError)` or `Fail.raise(JsError)`." };
    /// `FFI-08`
    pub const FFI_08: Self = Self { id: "FFI-08", text: "An exception or rejected promise from an `extern \"js\"` function that did NOT declare `Result` or `Fail` is a `panic`." };
    /// `FFI-23`
    pub const FFI_23: Self = Self { id: "FFI-23", text: "**Checking values from JS:** Every value that comes from JS, as a result or as an argument to an Asterion function that JS calls, SHALL be checked against its declared type at run time, including the contents of records and arrays. For example, `3.7` is not an `i32`. Strings with broken surrogate pairs are rejected. A mismatch is treated like a thrown exception. Values of type `JsValue` are not checked until they are decoded." };
    /// `FFI-24`
    pub const FFI_24: Self = Self { id: "FFI-24", text: "**C calls that may block:** Calls to `extern \"c\"` functions with a non-empty effect row SHALL NOT hold up other tasks; the runtime moves them to separate threads. Pure ones run directly. Consecutive calls may run on different threads, so libraries that require one fixed thread are not supported in v1." };
    /// `FFI-09`
    pub const FFI_09: Self = Self { id: "FFI-09", text: "On the native C target, nullable C pointers SHALL be typed as `Option[Ptr[T]]` (mapping `NULL` to `None`, non-null to `Some(ptr)` with null-pointer optimization)." };
    /// `FFI-10`
    pub const FFI_10: Self = Self { id: "FFI-10", text: "Each Asterion module compiled to the JS target SHALL emit a standard ES module (`.js`) alongside a matching TypeScript declaration file (`.d.ts`) and source map (`.js.map`)." };
    /// `FFI-11`
    pub const FFI_11: Self = Self { id: "FFI-11", text: "Exported (`pub`) Asterion types map to JS and TypeScript as follows:\n\n| Asterion | TypeScript |\n|---|---|\n| `i8`–`i32`, `u8`–`u32`, `usize`, `f32`, `f64` | `number` |\n| `i64`, `u64` | `bigint` |\n| `Bool`, `String`, `Char`, `Unit` | `boolean`, `string`, `string`, `undefined` |\n| Record | Object with `readonly` fields |\n| Variant with labeled fields | `{ readonly tag: \"Placed\", readonly id: number }` |\n| Variant with positional fields | `{ readonly tag: \"Paid\", readonly _0: number }` |\n| Tuple, `Array[T]` | `readonly` tuple, `readonly T[]` |\n| Opaque type | Branded type |\n| Pure function | Function |\n| Function with system effects | Function returning a `Promise` |\n| Function with `Fail[X]` | As above, but throws or rejects with an `AsterionError` that holds the `X` |\n| `List`, `Map`, `Set` | Opaque types with conversion functions |\n\n`Option` and `Result` follow the rule for variants. A function with any other effect, or with `unique`, `local`, or `once` parameters, is not exported to JS." };
    /// `FFI-12`
    pub const FFI_12: Self = Self { id: "FFI-12", text: "An `extern \"js\"` function returning a JS `Promise[T]` MAY be typed as returning `T / {Async}`; the JS backend SHALL await the promise transparently within Asterion's `Async` effect runtime." };
    /// `FFI-13`
    pub const FFI_13: Self = Self { id: "FFI-13", text: "An opaque `JsValue` type is provided in the JS target standard library for passing untyped foreign handles (e.g., DOM nodes, third-party library instances) safely across `extern \"js\"` boundaries without exposing raw JS semantics to Asterion code." };
    /// `FFI-14`
    pub const FFI_14: Self = Self { id: "FFI-14", text: "On native targets, `extern \"c\"` functions follow the platform C ABI (`cdecl` / System V / Win64)." };
    /// `FFI-15`
    pub const FFI_15: Self = Self { id: "FFI-15", text: "Only C-ABI-compatible types MAY cross an `extern \"c\"` boundary: fixed-width numeric primitives, `Bool`, `Ptr[T]`, `Option[Ptr[T]]`, `CStr`, function pointers, and `unboxed` records whose fields are C-ABI-compatible." };
    /// `FFI-16`
    pub const FFI_16: Self = Self { id: "FFI-16", text: "Asterion `String` values are UTF-8 and NOT null-terminated; passing strings to C requires explicit conversion to `CStr` (null-terminated) or passing `(Ptr[u8], usize)`." };
    /// `FFI-17`
    pub const FFI_17: Self = Self { id: "FFI-17", text: "Native FFI calls SHALL NOT invoke Asterion effect operations or suspend across C stack frames; callbacks passed to C SHALL be pure (or handle all effects internally)." };
    /// `FFI-18`
    pub const FFI_18: Self = Self { id: "FFI-18", text: "A `local` value or `Slice[T]` passed to an `extern` function SHALL NOT be retained by the foreign code after the call returns." };
    /// `FFI-19`
    pub const FFI_19: Self = Self { id: "FFI-19", text: "Foreign resources requiring explicit cleanup (e.g., file descriptors, database handles, manual allocations) SHOULD be wrapped in an opaque type per `[MOD-13]` and exposed through a scoped helper per `[MODE-25]`." };
    /// `FFI-20`
    pub const FFI_20: Self = Self { id: "FFI-20", text: "`extern \"c\"` blocks are compiled only on native targets; `extern \"js\"` blocks are compiled only on the JS target. \"The JS target\" covers both browsers and server-side JS such as Node." };
    /// `FFI-21`
    pub const FFI_21: Self = Self { id: "FFI-21", text: "`extern` declarations SHOULD be kept in dedicated adapter modules, with one file per platform (`[MOD-26]`). A package can enforce this with layers (`[PKG-09]`)." };
    /// `ARC-01`
    pub const ARC_01: Self = Self { id: "ARC-01", text: "The compiler is implemented in Rust as a **query-based incremental engine** (Salsa-style) shared directly by the CLI compiler (`asterion`) and the Language Server (`asterion-lsp`), separating top-level item signatures (`ItemTree`) from function bodies so body edits do not invalidate callers." };
    /// `ARC-02`
    pub const ARC_02: Self = Self { id: "ARC-02", text: "All frontend stages (lexing, parsing, module graph resolution, name resolution, type/effect/mode checking) SHALL be error-resilient, producing partial typed trees and diagnostics rather than aborting on the first error. Failed items are represented by poison sentinels that suppress cascading diagnostics (`[PAT-06]`):\n- A poison sentinel SHALL only be created together with a reported error, so a program containing one can never compile successfully.\n- Core containing poison SHALL NOT be lowered to MIR." };
    /// `ARC-03`
    pub const ARC_03: Self = Self { id: "ARC-03", text: "Syntax and IR nodes SHALL be arena-allocated (indexed IDs, `[PAT-03]`) to minimize pointer chasing. Core IR, MIR, and stored diagnostics SHALL NOT contain source positions, so whitespace and comment edits neither trigger rechecking nor leave diagnostics pointing at stale locations (`[PAT-01]`, `[PAT-12]`)." };
    /// `ARC-04`
    pub const ARC_04: Self = Self { id: "ARC-04", text: "Every compiler diagnostic SHALL reference the normative specification rule ID (e.g., `[MOD-05]`, `[MODE-09]`) when applicable." };
    /// `ARC-05`
    pub const ARC_05: Self = Self { id: "ARC-05", text: "Preserves all tokens, whitespace, comments, and source spans losslessly for formatting (`asterion fmt`), LSP navigation, and precise diagnostics." };
    /// `ARC-06`
    pub const ARC_06: Self = Self { id: "ARC-06", text: "Parsing a file SHALL NOT depend on any other file or resolved imports (guaranteed by `[LEX-24]` and `[MOD-07]`)." };
    /// `ARC-07`
    pub const ARC_07: Self = Self { id: "ARC-07", text: "Surface sugar (`if`/`else`, `for`/`while`, pipelines `|>`, labeled arguments, method calls, record updates, tagged templates, `deriving`) is completely desugared before or during lowering to Core. Trait calls become calls through explicit implementation arguments." };
    /// `ARC-08`
    pub const ARC_08: Self = Self { id: "ARC-08", text: "Core is an explicitly typed, effect-annotated, and mode-annotated lambda calculus. It contains:\n- functions with explicit type, row, and trait-implementation parameters, and recursion between top-level functions;\n- records, sum types, pattern matching, and variables that can be assigned;\n- `loop` with `break` and `continue`, so that loops need no recursion;\n- `perform`, `handle`, `resume`, and `defer`." };
    /// `ARC-09`
    pub const ARC_09: Self = Self { id: "ARC-09", text: "**Core Lint Invariant:** Core SHALL have a standalone, fast type/effect/mode verifier (`core-lint`) that can be run after every Core optimization pass (inlining, specialization, dead-code elimination) to catch compiler bugs immediately." };
    /// `ARC-10`
    pub const ARC_10: Self = Self { id: "ARC-10", text: "Core Asterion is the **single shared semantic boundary**: the reference interpreter and all backends start from it. The Lean model covers a subset of Core, which `design/formal/README.md` SHALL list exactly." };
    /// `ARC-11`
    pub const ARC_11: Self = Self { id: "ARC-11", text: "MIR gives every intermediate result a name and makes evaluation order explicit. It stays structured: it has `if`, `switch`, `loop`, and labeled blocks, but no free jumps.\n- The JS backend can then emit ordinary JS control flow, and inserting reference counts works on a tree.\n- Native backends turn this structure into basic blocks themselves." };
    /// `ARC-12`
    pub const ARC_12: Self = Self { id: "ARC-12", text: "Lowers algebraic effects:\n- Tail-resumptive handlers lower to direct evidence-passing calls (`[EFF-15]`).\n- Handlers are matched to operations by the types in Core (`[EFF-30]`), never by looking up an effect's name at runtime. The handlers for a row variable are passed separately from those for named effects.\n- Suspending / `Async` handlers lower to fiber/stack-switching primitives (Native) or to generators driven by the JS runtime (JS)." };
    /// `ARC-13`
    pub const ARC_13: Self = Self { id: "ARC-13", text: "Performs closure conversion (capturing environment structs, respecting `local` stack allocation where applicable); top-level `fn` definitions lower to static code pointers so closures cannot form strong reference cycles (`[MODE-30]`)." };
    /// `ARC-14`
    pub const ARC_14: Self = Self { id: "ARC-14", text: "On the Native path, performs **full monomorphization** of generic functions, types, and trait calls (`[TYP-31]`–`[TYP-33]`); on the JS path, generic functions are shared and take trait implementations as arguments. On the Native path, also inserts Perceus reference-counting operations (`dup`, `drop`, and in-place `reuse` for `unique` values per `[MODE-10]`) with no cycle collector required (`[MODE-29]`–`[MODE-31]`), and lowers `unboxed` structs to flat memory layouts." };
    /// `ARC-15`
    pub const ARC_15: Self = Self { id: "ARC-15", text: "**Native Backend:** Uses Cranelift for fast development builds and tests, and LLVM for optimized release builds, with constant-space self and general/mutual tail calls (`[EXP-30]`–`[EXP-31]`). Cranelift writes object files. The LLVM backend writes LLVM IR as text and runs a pinned version of `clang`, so the compiler itself does not link LLVM. The system linker combines the results with the runtime library." };
    /// `ARC-16`
    pub const ARC_16: Self = Self { id: "ARC-16", text: "**JS Backend:** Emits clean ES modules (`.js`), TypeScript declarations (`.d.ts`) per `[FFI-10]`–`[FFI-11]`, and source maps (`.js.map`), erasing modes after static verification per `[MODE-28]`. Self-recursive tail calls SHALL lower directly to `while (true)` loops without trampolines (`[EXP-30]`); general/mutual tail-call optimization is not guaranteed in v1 (`[EXP-31]`)." };
    /// `ARC-17`
    pub const ARC_17: Self = Self { id: "ARC-17", text: "**Formal Model:** Core Asterion (`[ARC-08]`) SHALL be formalized in Lean 4 with machine-checked proofs of Progress, Preservation, effect safety, and mode safety (`local` non-escape, `unique` non-aliasing, `once` values used at most once). The proof of `unique` non-aliasing is still outstanding." };
    /// `ARC-18`
    pub const ARC_18: Self = Self { id: "ARC-18", text: "**Reference Interpreter:** A small interpreter for Core, written for clarity rather than speed, defines the expected behavior. Generated and hand-written programs SHALL give the same output in the interpreter and in every backend. Once the Lean model has an executable evaluator, it SHALL be compared with the interpreter on the subset it covers." };
    /// `ARC-19`
    pub const ARC_19: Self = Self { id: "ARC-19", text: "**MIR Lint Invariant:** MIR SHALL have a standalone verifier (`mir-lint`) that runs after every MIR lowering or optimization pass. It SHALL check only the invariants that hold at that stage:\n- Always: every name is defined before use and only once, labels exist, types agree, `local` non-escape, and a single owner for every `once` value.\n- After cleanup lowering: pending `defer` expressions run exactly once on every path that leaves their block, including stopped and cancelled computations (`[EXP-33]`, `[EFF-28]`).\n- After reference-count insertion (native only): Perceus `dup`/`drop` balance." };
    /// `ARC-20`
    pub const ARC_20: Self = Self { id: "ARC-20", text: "**Bounded Compiler Fuel:** Parsing, type unification, trait resolution, pattern exhaustiveness checking, and monomorphization (`[TYP-32]`) SHALL enforce explicit recursion and iteration limits, emitting structured diagnostics rather than overflowing the stack or hanging `asterion-lsp`.\n- Limits SHALL be fixed, documented constants that do not depend on the machine or build profile. Lowering one is a breaking change.\n- Fuel SHALL be counted within a single query, so results do not depend on what is cached.\n- When the parser reaches its limit, it SHALL keep the remaining tokens in an error node, preserving `[ARC-05]`." };
    /// `ARC-21`
    pub const ARC_21: Self = Self { id: "ARC-21", text: "**Severity:** Anything this specification forbids is an error. Warnings are for code that is valid but probably wrong, such as unreachable match arms, unused variables and imports, and costly copies. `--deny-warnings` turns them into errors. There is no way to turn a warning off globally; a single one is silenced where it occurs, by rewriting the code (for example `let _ = x`)." };
    /// `ARC-22`
    pub const ARC_22: Self = Self { id: "ARC-22", text: "**Diagnostics:** Every diagnostic SHALL say what is wrong in plain words, point to the place, and suggest a fix where one is known. `asterion explain MODE-09` prints the rule behind it with an example." };
    /// `ARC-23`
    pub const ARC_23: Self = Self { id: "ARC-23", text: "**Commands:** The `asterion` program offers `new`, `check`, `build`, `run`, `test`, `fmt`, `doc`, `explain`, `debug`, `replay`, `update`, `publish`, `audit`, `schema`, and `lsp`." };
    /// `ARC-24`
    pub const ARC_24: Self = Self { id: "ARC-24", text: "**Formatting:** `asterion fmt` has one style and no options. Formatting SHALL NOT change the meaning of a program or lose comments, and formatting twice gives the same result as once." };
    /// `ARC-25`
    pub const ARC_25: Self = Self { id: "ARC-25", text: "**Reproducible builds:** The same source, lock file, and compiler version SHALL give byte-for-byte the same output." };
    /// `ARC-26`
    pub const ARC_26: Self = Self { id: "ARC-26", text: "**Stopping and cleanup:** When a computation is stopped (`[EFF-13]`), the operation it was waiting in returns a stop signal instead of a value. Compiled code checks for this signal after every call that can be stopped, runs its pending `defer` expressions, and passes the signal on. Both backends use this method; neither relies on C++ or JS exceptions for it." };
    /// `ARC-27`
    pub const ARC_27: Self = Self { id: "ARC-27", text: "**Mode checking on Core:** Modes are checked on Core rather than on source code, because Core has fewer constructs and explicit types. Every Core node can be traced back to its source (`[PAT-01]`), so messages still point to what the user wrote. The same checker runs after Core passes as the mode part of `core-lint` (`[ARC-09]`)." };
    /// `ARC-28`
    pub const ARC_28: Self = Self { id: "ARC-28", text: "**Order of checks:** If a function has type or effect errors, its modes are not checked, to avoid misleading follow-up messages. Errors in one function SHALL NOT prevent checking of others." };
    /// `ARC-29`
    pub const ARC_29: Self = Self { id: "ARC-29", text: "**Exported signatures:** MIR is mostly untyped towards the outside, but `.d.ts` files need types. MIR modules therefore carry the source-level signatures of exported declarations, so that the JS backend does not depend on Core." };
    /// `GRM-01`
    pub const GRM_01: Self = Self { id: "GRM-01", text: "Statements end at a newline or `;`. A newline does **not** end a statement when any of these holds:\n- The innermost brackets around it are `( )`, `[ ]`, or the `{ }` of a record, record update, or effect row.\n- The line is unfinished: its last token cannot end an expression, such as an operator, `,`, `=`, `=>`, `->`, or an opening bracket.\n- The next line starts with `|>`, `->`, `.`, `+`, `*`, `/`, `%`, `&&`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `..`, `..=`, `else`, `with`, or `deriving`." };
    /// `GRM-02`
    pub const GRM_02: Self = Self { id: "GRM-02", text: "A line starting with `-`, `||`, `(`, `[`, `{`, or `?` begins a new statement, because each of these can start an expression. To split a long expression at `-` or `||`, put the operator at the end of the line." };
    /// `GRM-03`
    pub const GRM_03: Self = Self { id: "GRM-03", text: "A line starting with `|` continues the previous line only inside a sum type declaration or a pattern. Elsewhere it starts a closure." };
    /// `GRM-04`
    pub const GRM_04: Self = Self { id: "GRM-04", text: "Match arms, handler clauses, and the signatures inside `effect`, `trait`, and `extern` are separated by a newline, `,`, or `;`. Record fields and arguments are separated by `,`." };
    /// `GRM-05`
    pub const GRM_05: Self = Self { id: "GRM-05", text: "Every variant of a sum type starts with `|`, including the first. `type A = B` is therefore always an alias, and `type A = | B` is always a sum type with one variant." };
    /// `GRM-06`
    pub const GRM_06: Self = Self { id: "GRM-06", text: "`as`, `from`, and `pkg` have special meaning only in the positions shown and are otherwise ordinary identifiers." };
    /// `GRM-07`
    pub const GRM_07: Self = Self { id: "GRM-07", text: "An effect row belongs to the nearest function type on its left: in `fn(A) -> fn(B) -> C / E`, the inner function has the effects. Parentheses change this: `fn(A) -> (fn(B) -> C) / E`." };
    /// `GRM-08`
    pub const GRM_08: Self = Self { id: "GRM-08", text: "A row written as a bare name SHALL be a row variable. A single effect is written in braces: `/ {Http}`." };
    /// `GRM-09`
    pub const GRM_09: Self = Self { id: "GRM-09", text: "Primitive type names (`i32`, `f64`, ...) are lowercase by exception to `[LEX-08]` and SHALL NOT be redefined." };
    /// `GRM-10`
    pub const GRM_10: Self = Self { id: "GRM-10", text: "An assignment may appear only as a statement, the body of a match arm or handler clause, or the body of a closure. It SHALL NOT appear inside a larger expression." };
    /// `GRM-11`
    pub const GRM_11: Self = Self { id: "GRM-11", text: "**Precedence**, from loosest to tightest: `|>`, `||`, `&&`, comparisons, ranges, `+ -`, `* / %`, unary `- !`, then `.`, calls, indexing, and `?`. Binary operators group to the left. Comparisons and ranges do not chain: `a < b < c` is a compile-time error." };
    /// `GRM-12`
    pub const GRM_12: Self = Self { id: "GRM-12", text: "A closure, `return`, and everything after them extend as far right as possible. To use a closure as an operand, put it in parentheses." };
    /// `GRM-13`
    pub const GRM_13: Self = Self { id: "GRM-13", text: "**Headers:** The expression between `if`, `match`, `handle`, `in`, or `while` and its `{` SHALL NOT contain a record creation (`Order { ... }`) unless it is inside parentheses or brackets." };
    /// `GRM-14`
    pub const GRM_14: Self = Self { id: "GRM-14", text: "In an expression, `[ ]` after a value always means indexing. Type arguments are not written in expressions; annotate the binding instead: `let queue: Queue[i32] = Queue.new()`." };
    /// `GRM-15`
    pub const GRM_15: Self = Self { id: "GRM-15", text: "`?` after an expression is the postfix operator `[EFF-18]`. Where an expression is expected, it starts a typed hole `[LEX-10]`." };
    /// `GRM-16`
    pub const GRM_16: Self = Self { id: "GRM-16", text: "In a pipeline, a trailing `?` applies to the result of the stage: `x |> parse()?` means `parse(x)?`. `_` may appear only as a direct argument of a stage (`[EXP-11]`)." };
    /// `GRM-17`
    pub const GRM_17: Self = Self { id: "GRM-17", text: "The range check for a number literal includes a `-` directly before it, so `-2147483648` is a valid `i32`. Precedence is not affected: `-2.abs()` means `-(2.abs())`." };
    /// `GRM-18`
    pub const GRM_18: Self = Self { id: "GRM-18", text: "`(e)` is grouping, `()` is the `Unit` value, and `(a, b)` is a tuple. `[a, b]` creates an `Array`." };
    /// `GRM-19`
    pub const GRM_19: Self = Self { id: "GRM-19", text: "`..` may appear once in a record pattern, as its last item. The type name is optional when the type is already known: `{ id, .. }` and `Order { id, .. }` are both allowed." };
    /// `GRM-20`
    pub const GRM_20: Self = Self { id: "GRM-20", text: "An or-pattern in a closure parameter SHALL be in parentheses, because `|` ends the parameter list." };
    /// `GRM-21`
    pub const GRM_21: Self = Self { id: "GRM-21", text: "Text that does not follow this grammar is a compile-time error. The compiler still reads the rest of the file and reports further errors (`[ARC-02]`)." };
    /// `PRG-01`
    pub const PRG_01: Self = Self { id: "PRG-01", text: "A program starts at the function `main` in the module `main` (`src/main.ast`). A package without that module is a library.\n```ml\nimport std/console.{Console}\n\nfn main() -> Unit / {Console} {\n  Console.print(\"Hello!\")\n}\n```" };
    /// `PRG-02`
    pub const PRG_02: Self = Self { id: "PRG-02", text: "`main` SHALL have no parameters and no type parameters, and SHALL return `Unit` or `ExitCode`. Command-line arguments are read with `Env.args()`." };
    /// `PRG-03`
    pub const PRG_03: Self = Self { id: "PRG-03", text: "The effect row of `main` MAY contain only system effects (`[PRG-06]`) and `Fail[X]`, where `X` implements `Display`. Every other effect SHALL be handled inside the program. The row of `main` therefore lists everything the program can do to the outside world." };
    /// `PRG-10`
    pub const PRG_10: Self = Self { id: "PRG-10", text: "Library code SHALL NOT assume which handlers `main` installs. Its signatures name the effects it needs, and nothing else is available to it." };
    /// `PRG-04`
    pub const PRG_04: Self = Self { id: "PRG-04", text: "Top-level `let` values SHALL be pure. They are evaluated before `main`, each one after the values it uses, regardless of their order in the file. Values that depend on each other in a cycle are a compile-time error." };
    /// `PRG-05`
    pub const PRG_05: Self = Self { id: "PRG-05", text: "The program ends when `main` ends:\n- If `main` returns `Unit`, the exit code is 0. If it returns an `ExitCode`, that code is used.\n- If a `Fail` reaches the end of `main`, the error is written to standard error and the exit code is 1.\n- If the program panics, the message is written to standard error and the exit code is 101.\n- If the operating system asks the program to stop (Ctrl-C or `SIGTERM`), `main` is cancelled and pending `defer` expressions run per `[EXP-33]`. A second request ends the program immediately.\n- In a browser, there is no exit code, and errors are written to the browser console.\n- There is no function that exits the program directly, because it would skip pending `defer` expressions." };
    /// `PRG-06`
    pub const PRG_06: Self = Self { id: "PRG-06", text: "System effects are the standard effects whose real implementation comes from the runtime. Using one on a target that does not provide it is a compile-time error.\n\n| Effect | Purpose | Native | Browser | Server-side JS |\n|---|---|---|---|---|\n| `Async` | Tasks, channels, and timers | yes | yes | yes |\n| `Console` | Standard input and output | yes | output only | yes |\n| `Clock` | Current time | yes | yes | yes |\n| `Random` | Secure random numbers | yes | yes | yes |\n| `Env` | Arguments and environment variables | yes | no | yes |\n| `Files` | File system | yes | no | yes |\n| `Process` | Starting other programs | yes | no | yes |\n| `Net` | Network connections | yes | HTTP and WebSocket only | yes |\n| `IO` | Calls to foreign code | yes | yes | yes |\n\nThey are imported from the standard library, e.g. `import std/net.{Net}`, `import std/async.{Async}`, and `import std/foreign.{IO}`." };
    /// `PRG-07`
    pub const PRG_07: Self = Self { id: "PRG-07", text: "System effects other than `IO` are ordinary effects: any part of a program, such as a test, MAY handle them itself instead of using the real implementation. The program's own handler takes priority per `[EFF-30]`." };
    /// `PRG-08`
    pub const PRG_08: Self = Self { id: "PRG-08", text: "`IO` has no operations, so it cannot be handled. It marks code that reaches the outside world through `extern`, and it stays visible in every caller's row up to `main`." };
    /// `PRG-09`
    pub const PRG_09: Self = Self { id: "PRG-09", text: "An application effect such as `Db` or `Orders` is connected to the real world by a **handler function**: a function that takes a body using the effect and handles it, using system effects to do so. `main` combines handler functions.\n```ml\n// in an adapter module\npub fn with_postgres[T, E](url: String, body: local once fn() -> T / {Db | E})\n  -> T / {Net, Async, Fail[DbError] | E} {\n  let pool = Pool.open(url)     // can fail: no database, no program\n  defer pool.close()\n  handle body() {\n    Db.query(query) => resume(Result.catch(|| pool.run(query)))\n  }\n}\n\n// in main.ast\nfn main() -> Unit / {Env, Net, Async, Fail[StartupError], Fail[DbError]} {\n  let config = load_config()\n  postgres.with_postgres(config.db_url, || {\n    server.run(config.port, orders.handle_request)\n  })\n}\n```\nA failing query is reported where it was made (`[EFF-44]`), so it does not end the program. A test calls the same code with a different handler function, for example one that keeps its data in memory." };
    /// `RMT-01`
    pub const RMT_01: Self = Self { id: "RMT-01", text: "An effect marked `deriving (Remote)` can be called over a network. Neither the effect nor its operations SHALL have type parameters. Every parameter and result type SHALL implement `Codec`, which rules out functions and `local` values.\n```ml\npub effect OrderApi {\n  fn place(order: NewOrder) -> Result[OrderId, OrderError]\n  fn status(id: OrderId) -> OrderStatus\n} deriving (Remote)\n```" };
    /// `RMT-02`
    pub const RMT_02: Self = Self { id: "RMT-02", text: "**Failures are visible:** Calling an operation of a remote effect also requires `Fail[RemoteError]` at the place of the call, whichever handler is installed. `RemoteError` covers problems with the call itself: the server cannot be reached, the call timed out, access was denied, the data was not accepted, or the server failed. Expected business errors belong in the operation's own result type." };
    /// `RMT-03`
    pub const RMT_03: Self = Self { id: "RMT-03", text: "The compiler generates a handler function (`[PRG-09]`) named `client` that sends each operation to a server. The server's answer is decoded before the caller sees it.\n```ml\n// generated: fn client[T, E](server: Server, body: local once fn() -> T / {OrderApi | E}) -> T / {Net, Async | E}\nOrderApi.client(server, || {\n  match Result.catch(|| OrderApi.place(order)) {\n    Ok(Ok(id))     => show_receipt(id)\n    Ok(Err(error)) => show_problem(error)\n    Err(remote)    => show_retry(remote)\n  }\n})\n```" };
    /// `RMT-04`
    pub const RMT_04: Self = Self { id: "RMT-04", text: "Every call SHALL have a time limit, with a default set on the client. The remaining time is sent along, so the server can stop work nobody is waiting for." };
    /// `RMT-05`
    pub const RMT_05: Self = Self { id: "RMT-05", text: "Every call carries a unique request ID, which stays the same when the call is retried. The client SHALL only retry a call that may have reached the server if the server has announced that it remembers answers (`[RMT-09]`)." };
    /// `RMT-06`
    pub const RMT_06: Self = Self { id: "RMT-06", text: "The compiler generates a sum type `Call` with one variant for each operation, such as `Place(NewOrder)` and `Status(OrderId)`. Incoming data SHALL be decoded, including the checks of opaque types (`[MOD-21]`), before a `Call` exists. Data that fails is refused without running application code." };
    /// `RMT-07`
    pub const RMT_07: Self = Self { id: "RMT-07", text: "`call.run()` performs the operation once and returns the encoded response. The server handles it like any other effect. The operation's result is encoded:\n```ml\nfn answer(call: OrderApi.Call, caller: Caller) -> Response / {Orders} {\n  handle call.run() {\n    OrderApi.place(order) => resume(Orders.place(caller, order))\n    OrderApi.status(id)   => resume(Orders.status(caller, id))\n  }\n}\n```\nIf answering a call raises a `Fail`, the server logs it, reports \"the server failed\" to that caller without details, and goes on serving others." };
    /// `RMT-08`
    pub const RMT_08: Self = Self { id: "RMT-08", text: "**Access:** The generated function `serve` makes a route for a web server. Besides `answer`, it requires a function that decides who may make each call and says who the caller is. Because that function matches on `Call`, adding an operation without deciding its access is a compile-time error.\n```ml\n// generated: fn serve[C, E](\n//   access: fn(local Request, Call) -> Result[C, Denied] / E,\n//   answer: fn(Call, C) -> Response / E,\n// ) -> Route[E]\n\nfn access(request: local Request, call: OrderApi.Call) -> Result[Caller, Denied] {\n  match call {\n    Place(_)  => signed_in(request)\n    Status(_) => Ok(Anyone)\n  }\n}\n```" };
    /// `RMT-09`
    pub const RMT_09: Self = Self { id: "RMT-09", text: "**Repeated calls:** A server MAY remember its answer for each request ID and return it when the same ID arrives again. The answer SHOULD be saved in the same database transaction as the work itself. Operations that only read can be excluded." };
    /// `RMT-10`
    pub const RMT_10: Self = Self { id: "RMT-10", text: "Client and server SHALL offer one place to observe all calls, with the operation name, request ID, trace ID, duration, and outcome. Arguments and results are only included on request." };
    /// `RMT-11`
    pub const RMT_11: Self = Self { id: "RMT-11", text: "`Secret[T]` holds a value that SHALL NOT appear in logs. Its `Debug` and `Display` output is always `[hidden]`. It is encoded normally, so it can be sent and received." };
    /// `RMT-12`
    pub const RMT_12: Self = Self { id: "RMT-12", text: "The encoding uses the names of effects, operations, fields, and variants, so renaming one is a breaking change." };
    /// `RMT-13`
    pub const RMT_13: Self = Self { id: "RMT-13", text: "`asterion schema check` compares remote effects and listed stored types with a committed description of the last release, and fails on breaking changes. It knows which side may be older: servers are updated before their clients, and stored data is never updated.\n\n| Change | In a request or stored data | In a response |\n|---|---|---|\n| New `Option` field | safe | safe |\n| New required field | breaks | safe |\n| Removed field | safe | breaks, unless it was an `Option` |\n| New variant | safe | breaks |\n| Removed variant | breaks | safe |\n| Renamed field or variant, or changed field type | breaks | breaks |\n\nBreaking changes to stored data are made by adding a version: `type StoredOrder = | V1(OrderV1) | V2(Order)`, plus an ordinary function that converts old versions." };
    /// `RMT-14`
    pub const RMT_14: Self = Self { id: "RMT-14", text: "The toolchain SHALL be able to export a remote effect as an OpenAPI description for callers not written in Asterion." };
    /// `PKG-01`
    pub const PKG_01: Self = Self { id: "PKG-01", text: "A package is a directory with a file `asterion.toml`, and its modules are in `src/`.\n```toml\n[package]\nname = \"shop\"\nversion = \"1.4.0\"\nasterion = \"1.0\"              # language version the code is written for\ntargets = [\"native\"]          # any of: native, browser, node\n\n[dependencies]\npostgres = \"2.1\"\nshop_api = { path = \"../shop_api\" }\n\n[dev_dependencies]            # only for tests\nfake_clock = \"1.0\"\n```" };
    /// `PKG-02`
    pub const PKG_02: Self = Self { id: "PKG-02", text: "Package names follow the rules for module names (`[LEX-07]`). Versions follow Semantic Versioning." };
    /// `PKG-03`
    pub const PKG_03: Self = Self { id: "PKG-03", text: "Every module of a package SHALL compile for each of its targets. Using a system effect that a target does not provide is an error when the package is checked, not when someone uses it." };
    /// `PKG-04`
    pub const PKG_04: Self = Self { id: "PKG-04", text: "A **workspace** is a directory whose `asterion.toml` lists several packages. They share one lock file and one set of dependency versions." };
    /// `PKG-05`
    pub const PKG_05: Self = Self { id: "PKG-05", text: "The first part of an import path may be the name of a dependency. `import postgres/pool` is the module `src/pool.ast` of `postgres`, and `import postgres` is its `src/lib.ast`. `std` is the standard library and always available. A dependency and a top-level module with the same name are a compile-time error." };
    /// `PKG-06`
    pub const PKG_06: Self = Self { id: "PKG-06", text: "Only `pub` declarations can be imported from another package, and only from packages listed as dependencies. Dependencies of dependencies are not available." };
    /// `PKG-07`
    pub const PKG_07: Self = Self { id: "PKG-07", text: "**One version of everything a package can see:** Versions are compatible if they have the same first number (for `0.x` versions, the same first two). Of compatible versions, a program contains only one. Versions that are not compatible MAY exist side by side, as long as no package can see two of them. Their types, effects, and traits are then unrelated and can never meet.\n- A package **sees** its own dependencies, and any package named in the public declarations of a package it sees. Public declarations include signatures, public types, and trait implementations for public types, but not what an `opaque` type wraps.\n- Packages that contain `extern` declarations SHALL NOT exist in two versions, because foreign code can have global state and names that collide.\n- If these rules cannot be met, the build fails and shows which packages need which version, and where the types appear in public declarations.\n\n```text\nshop ─┬─ invoices ── json 1.8    used only inside invoices\n      └─ reports ─── json 2.3    used only inside reports: both versions are allowed\n```" };
    /// `PKG-08`
    pub const PKG_08: Self = Self { id: "PKG-08", text: "`asterion.lock` records the exact version and content hash of every package. Builds use it unchanged; only `asterion update` changes it. A package whose content does not match its hash is rejected." };
    /// `PKG-14`
    pub const PKG_14: Self = Self { id: "PKG-14", text: "**Version numbers are checked:** `asterion publish` compares the public declarations with the previous release and determines the smallest version number allowed. The author MAY choose a higher one, for example when behavior changes, but not a lower one. `asterion publish --check` only reports the result and the reasons.\n\n| Change | Number |\n|---|---|\n| Removing or changing a public declaration, including any change to an effect row | first |\n| Adding a variant, a field of a record that is not `opaque`, an effect operation, or a trait function without a default | first |\n| Containing `extern` declarations for the first time, dropping a target, or requiring a newer language version | first |\n| Moving to an incompatible version of a dependency that appears in public declarations | first |\n| Adding a public declaration | second |\n| Everything else | third |\n\nA change that the compiler cannot show to be harmless counts as a change of the first number. In `0.x` versions, the second number takes the place of the first, and the third that of the second." };
    /// `PKG-15`
    pub const PKG_15: Self = Self { id: "PKG-15", text: "**Updates explain themselves:** `asterion update` moves dependencies to the newest compatible versions and shows for each what was added, whether new functions use system effects that the package did not use before, and whether new `extern` declarations appeared:\n```text\npostgres 2.1.0 → 2.2.0    3 new functions, no new effects\nkafka    1.4.2 → 1.5.0    1 new function, which uses Net for the first time\njson     1.8.3            2.0.0 is available: 2 breaking changes (asterion update json@2)\n```\nIt compares the versions itself instead of trusting the version number, and rejects a release that breaks `[PKG-14]`." };
    /// `PKG-09`
    pub const PKG_09: Self = Self { id: "PKG-09", text: "A package MAY declare layers. The compiler then rejects imports that cross them in the wrong direction, so the intended architecture cannot erode:\n```toml\n[layers]\ndomain = { modules = [\"domain\"], uses = [], packages = [\"shop_api\"] }\napp = { modules = [\"app\"], uses = [\"domain\"] }\nadapters = { modules = [\"adapters\"], uses = [\"domain\", \"app\"], foreign = true }\n```\n- A name in `modules` covers that module and everything below it. Every module except `main`, `lib`, and test files SHALL be in exactly one layer.\n- A module may import from its own layer and the layers listed in `uses`. `main`, `lib`, and test files may import from all of them.\n- `packages` lists the dependencies a layer may import, besides the standard library. Without it, all are allowed.\n- Only layers with `foreign = true` may contain `extern` declarations." };
    /// `PKG-10`
    pub const PKG_10: Self = Self { id: "PKG-10", text: "Fetching, checking, or building a package SHALL NOT run any code from it. There are no build scripts or install hooks." };
    /// `PKG-11`
    pub const PKG_11: Self = Self { id: "PKG-11", text: "A package that contains `extern` declarations can do things its effect rows do not show. The program being built SHALL list every such dependency, including indirect ones; otherwise the build fails:\n```toml\n[trust]\nforeign = [\"postgres\", \"kafka\"]\n```\nThe standard library is trusted." };
    /// `PKG-12`
    pub const PKG_12: Self = Self { id: "PKG-12", text: "`asterion audit` lists each dependency with the system effects its public functions use and whether it contains `extern` declarations." };
    /// `PKG-13`
    pub const PKG_13: Self = Self { id: "PKG-13", text: "In v1, a dependency comes from a directory (`path`), a Git repository with a fixed commit (`git`, `commit`), or the package registry (a version number). A published version SHALL never change. How the registry itself works is outside this specification." };
    /// `TOL-01`
    pub const TOL_01: Self = Self { id: "TOL-01", text: "A package MAY define its own lints in `asterion.toml`. A lint is a piece of code to look for, optionally limited by types:\n```toml\n[[lint]]\nname = \"money_stays_exact\"\npattern = \"$amount.to_f64()\"\nwhere = { amount = \"shop_api.Money\" }\nmessage = \"Floats lose cents. Use round() instead.\"\nfix = \"$amount.round(2)\"          # optional\nexcept = [\"adapters/reports\"]     # optional: modules where it does not apply\n```" };
    /// `TOL-02`
    pub const TOL_02: Self = Self { id: "TOL-02", text: "**Matching:** A pattern is an Asterion expression in which `$name` stands for any expression. The same name used twice has to match the same code.\n- Names in a pattern are resolved, so renamed imports and different ways to write a call make no difference.\n- `where` requires the expression to have the given type. The compiler checks that every type and name in a lint exists." };
    /// `TOL-03`
    pub const TOL_03: Self = Self { id: "TOL-03", text: "A match is reported as a warning with the lint's name (`[ARC-21]`), in the editor as well. Lints apply only to the package or workspace that defines them, never to its dependencies or users." };
    /// `TOL-04`
    pub const TOL_04: Self = Self { id: "TOL-04", text: "`trace(value)`, in the prelude, prints the value with its position to the error output and returns it. It works everywhere, including pure functions, and is not part of the effect row:\n```ml\nfn trace[T: Debug](value: T) -> T\n```\nIt is only for finding bugs. The compiler warns about every use, and release builds reject it. How often and in which order pure code prints is not specified." };
    /// `TOL-05`
    pub const TOL_05: Self = Self { id: "TOL-05", text: "`asterion debug` lets editors set breakpoints, step through the source, and look at variables, using the Debug Adapter Protocol. Values are shown as Asterion values. Development builds SHALL contain the information needed for this: source maps on JS, and DWARF on native targets." };
    /// `TOL-06`
    pub const TOL_06: Self = Self { id: "TOL-06", text: "**Recording:** `asterion run --record file` stores everything a program receives from outside: the answers of all system effects, and the order in which tasks received messages and answers. This is complete, because pure code always gives the same result (`[EFF-06]`)." };
    /// `TOL-07`
    pub const TOL_07: Self = Self { id: "TOL-07", text: "**Replaying:** `asterion replay file` runs the program again with the recorded answers and without touching the outside world. In the debugger, replaying also allows stepping backwards.\n- It requires the same source code as the recording and says so if the code is different.\n- Results of `extern` functions outside the standard library are recorded if their types implement `Encode`. Replaying stops with an explanation at the first call whose result could not be recorded." };
    /// `TOL-08`
    pub const TOL_08: Self = Self { id: "TOL-08", text: "**Private data:** The content of a `Secret` (`[RMT-11]`) SHALL NOT be recorded; replaying asks for a replacement when the program uses it. Other data, such as received messages, is recorded as it is, so recordings SHALL be treated like production data. `asterion run --record` says so." };

    /// All rules, in the order of the specification.
    pub const ALL: &[Self] = &[
        Self::LEX_01,
        Self::LEX_02,
        Self::LEX_03,
        Self::LEX_04,
        Self::LEX_05,
        Self::LEX_06,
        Self::LEX_07,
        Self::LEX_08,
        Self::LEX_09,
        Self::LEX_10,
        Self::LEX_11,
        Self::LEX_12,
        Self::LEX_13,
        Self::LEX_14,
        Self::LEX_15,
        Self::LEX_16,
        Self::LEX_17,
        Self::LEX_18,
        Self::LEX_19,
        Self::LEX_20,
        Self::LEX_21,
        Self::LEX_22,
        Self::LEX_23,
        Self::LEX_24,
        Self::LEX_25,
        Self::MOD_01,
        Self::MOD_02,
        Self::MOD_03,
        Self::MOD_04,
        Self::MOD_05,
        Self::MOD_06,
        Self::MOD_07,
        Self::MOD_08,
        Self::MOD_24,
        Self::MOD_28,
        Self::MOD_29,
        Self::MOD_09,
        Self::MOD_10,
        Self::MOD_11,
        Self::MOD_12,
        Self::MOD_13,
        Self::MOD_14,
        Self::MOD_15,
        Self::MOD_16,
        Self::MOD_17,
        Self::MOD_18,
        Self::MOD_21,
        Self::MOD_19,
        Self::MOD_20,
        Self::MOD_22,
        Self::MOD_23,
        Self::MOD_25,
        Self::MOD_27,
        Self::MOD_26,
        Self::TYP_01,
        Self::TYP_02,
        Self::TYP_03,
        Self::TYP_04,
        Self::TYP_05,
        Self::TYP_06,
        Self::TYP_07,
        Self::TYP_08,
        Self::TYP_09,
        Self::TYP_10,
        Self::TYP_11,
        Self::TYP_40,
        Self::TYP_12,
        Self::TYP_13,
        Self::TYP_14,
        Self::TYP_15,
        Self::TYP_41,
        Self::TYP_16,
        Self::TYP_17,
        Self::TYP_18,
        Self::TYP_19,
        Self::TYP_20,
        Self::TYP_21,
        Self::TYP_22,
        Self::TYP_23,
        Self::TYP_34,
        Self::TYP_35,
        Self::TYP_36,
        Self::TYP_37,
        Self::TYP_38,
        Self::TYP_24,
        Self::TYP_25,
        Self::TYP_26,
        Self::TYP_42,
        Self::TYP_39,
        Self::TYP_27,
        Self::TYP_28,
        Self::TYP_29,
        Self::TYP_30,
        Self::TYP_51,
        Self::TYP_31,
        Self::TYP_32,
        Self::TYP_33,
        Self::TYP_43,
        Self::TYP_44,
        Self::TYP_45,
        Self::TYP_46,
        Self::TYP_47,
        Self::TYP_48,
        Self::TYP_49,
        Self::TYP_50,
        Self::EFF_01,
        Self::EFF_02,
        Self::EFF_03,
        Self::EFF_44,
        Self::EFF_04,
        Self::EFF_05,
        Self::EFF_06,
        Self::EFF_07,
        Self::EFF_08,
        Self::EFF_09,
        Self::EFF_10,
        Self::EFF_37,
        Self::EFF_38,
        Self::EFF_11,
        Self::EFF_12,
        Self::EFF_39,
        Self::EFF_13,
        Self::EFF_14,
        Self::EFF_15,
        Self::EFF_16,
        Self::EFF_27,
        Self::EFF_28,
        Self::EFF_29,
        Self::EFF_30,
        Self::EFF_17,
        Self::EFF_18,
        Self::EFF_40,
        Self::EFF_19,
        Self::EFF_20,
        Self::EFF_21,
        Self::EFF_22,
        Self::EFF_41,
        Self::EFF_23,
        Self::EFF_42,
        Self::EFF_43,
        Self::EFF_24,
        Self::EFF_31,
        Self::EFF_32,
        Self::EFF_33,
        Self::EFF_34,
        Self::EFF_35,
        Self::EFF_36,
        Self::EFF_25,
        Self::EFF_26,
        Self::MODE_01,
        Self::MODE_02,
        Self::MODE_03,
        Self::MODE_36,
        Self::MODE_04,
        Self::MODE_05,
        Self::MODE_06,
        Self::MODE_07,
        Self::MODE_08,
        Self::MODE_09,
        Self::MODE_10,
        Self::MODE_38,
        Self::MODE_11,
        Self::MODE_33,
        Self::MODE_34,
        Self::MODE_35,
        Self::MODE_37,
        Self::MODE_39,
        Self::MODE_17,
        Self::MODE_18,
        Self::MODE_20,
        Self::MODE_21,
        Self::MODE_22,
        Self::MODE_40,
        Self::MODE_32,
        Self::MODE_25,
        Self::MODE_26,
        Self::MODE_27,
        Self::MODE_28,
        Self::MODE_29,
        Self::MODE_30,
        Self::MODE_31,
        Self::EXP_01,
        Self::EXP_02,
        Self::EXP_45,
        Self::EXP_03,
        Self::EXP_04,
        Self::EXP_05,
        Self::EXP_06,
        Self::EXP_07,
        Self::EXP_08,
        Self::EXP_09,
        Self::EXP_10,
        Self::EXP_11,
        Self::EXP_12,
        Self::EXP_13,
        Self::EXP_14,
        Self::EXP_15,
        Self::EXP_16,
        Self::EXP_17,
        Self::EXP_18,
        Self::EXP_46,
        Self::EXP_47,
        Self::EXP_19,
        Self::EXP_20,
        Self::EXP_21,
        Self::EXP_22,
        Self::EXP_23,
        Self::EXP_24,
        Self::EXP_25,
        Self::EXP_26,
        Self::EXP_27,
        Self::EXP_28,
        Self::EXP_29,
        Self::EXP_30,
        Self::EXP_31,
        Self::EXP_43,
        Self::EXP_44,
        Self::EXP_48,
        Self::EXP_32,
        Self::EXP_33,
        Self::EXP_34,
        Self::EXP_35,
        Self::EXP_36,
        Self::EXP_37,
        Self::EXP_38,
        Self::EXP_39,
        Self::EXP_40,
        Self::EXP_41,
        Self::EXP_42,
        Self::FFI_01,
        Self::FFI_02,
        Self::FFI_03,
        Self::FFI_22,
        Self::FFI_04,
        Self::FFI_05,
        Self::FFI_06,
        Self::FFI_07,
        Self::FFI_08,
        Self::FFI_23,
        Self::FFI_24,
        Self::FFI_09,
        Self::FFI_10,
        Self::FFI_11,
        Self::FFI_12,
        Self::FFI_13,
        Self::FFI_14,
        Self::FFI_15,
        Self::FFI_16,
        Self::FFI_17,
        Self::FFI_18,
        Self::FFI_19,
        Self::FFI_20,
        Self::FFI_21,
        Self::ARC_01,
        Self::ARC_02,
        Self::ARC_03,
        Self::ARC_04,
        Self::ARC_05,
        Self::ARC_06,
        Self::ARC_07,
        Self::ARC_08,
        Self::ARC_09,
        Self::ARC_10,
        Self::ARC_11,
        Self::ARC_12,
        Self::ARC_13,
        Self::ARC_14,
        Self::ARC_15,
        Self::ARC_16,
        Self::ARC_17,
        Self::ARC_18,
        Self::ARC_19,
        Self::ARC_20,
        Self::ARC_21,
        Self::ARC_22,
        Self::ARC_23,
        Self::ARC_24,
        Self::ARC_25,
        Self::ARC_26,
        Self::ARC_27,
        Self::ARC_28,
        Self::ARC_29,
        Self::GRM_01,
        Self::GRM_02,
        Self::GRM_03,
        Self::GRM_04,
        Self::GRM_05,
        Self::GRM_06,
        Self::GRM_07,
        Self::GRM_08,
        Self::GRM_09,
        Self::GRM_10,
        Self::GRM_11,
        Self::GRM_12,
        Self::GRM_13,
        Self::GRM_14,
        Self::GRM_15,
        Self::GRM_16,
        Self::GRM_17,
        Self::GRM_18,
        Self::GRM_19,
        Self::GRM_20,
        Self::GRM_21,
        Self::PRG_01,
        Self::PRG_02,
        Self::PRG_03,
        Self::PRG_10,
        Self::PRG_04,
        Self::PRG_05,
        Self::PRG_06,
        Self::PRG_07,
        Self::PRG_08,
        Self::PRG_09,
        Self::RMT_01,
        Self::RMT_02,
        Self::RMT_03,
        Self::RMT_04,
        Self::RMT_05,
        Self::RMT_06,
        Self::RMT_07,
        Self::RMT_08,
        Self::RMT_09,
        Self::RMT_10,
        Self::RMT_11,
        Self::RMT_12,
        Self::RMT_13,
        Self::RMT_14,
        Self::PKG_01,
        Self::PKG_02,
        Self::PKG_03,
        Self::PKG_04,
        Self::PKG_05,
        Self::PKG_06,
        Self::PKG_07,
        Self::PKG_08,
        Self::PKG_14,
        Self::PKG_15,
        Self::PKG_09,
        Self::PKG_10,
        Self::PKG_11,
        Self::PKG_12,
        Self::PKG_13,
        Self::TOL_01,
        Self::TOL_02,
        Self::TOL_03,
        Self::TOL_04,
        Self::TOL_05,
        Self::TOL_06,
        Self::TOL_07,
        Self::TOL_08,
    ];
}
