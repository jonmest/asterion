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
    pub const LEX_11: Self = Self { id: "LEX-11", text: "The following tokens are reserved keywords and SHALL NOT be used as identifiers (`module` is reserved for future use):\n- Declarations: `module`, `import`, `pub`, `type`, `opaque`, `unboxed`, `trait`, `impl`, `effect`, `fn`, `does`, `let`, `mut`, `extern`, `test`, `deriving`\n- Control flow: `match`, `if`, `else`, `for`, `while`, `in`, `break`, `continue`, `return`, `defer`, `handle`, `resume`, `try`, `with`\n- Modes & literals: `local`, `kept`, `unique`, `once`, `true`, `false`, `self`, `Self`" };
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
    pub const MOD_03: Self = Self { id: "MOD-03", text: "Test files MAY live alongside source files (e.g., `order_test.ast`) or in a dedicated `tests/` directory; test modules MAY import internal (`pub(pkg)`) or public items per `[MOD-10]`. A test file is a module whose name ends in `_test`, or one in the directory `tests/` next to `src/`, whose path starts with `tests/`. A directory `tests/` inside `src/` holds ordinary modules; a package with test files in `tests/` next to `src/` SHALL NOT also have it, because their paths would be the same. Test files are left out of normal builds, and only test files MAY import them. Those of a dependency are not read." };
    /// `MOD-04`
    pub const MOD_04: Self = Self { id: "MOD-04", text: "Module imports SHALL form a directed acyclic graph (DAG) across the entire workspace." };
    /// `MOD-05`
    pub const MOD_05: Self = Self { id: "MOD-05", text: "If module `A` transitively imports module `A`, the compiler SHALL reject the build and emit the full cycle path (e.g., `order -> billing -> user -> order`)." };
    /// `MOD-06`
    pub const MOD_06: Self = Self { id: "MOD-06", text: "Mutually recursive types or functions SHALL be defined within the same module." };
    /// `MOD-07`
    pub const MOD_07: Self = Self { id: "MOD-07", text: "All `import` declarations SHALL appear at the top of the file before any other declarations." };
    /// `MOD-08`
    pub const MOD_08: Self = Self { id: "MOD-08", text: "Imports are qualified by default (`import domain/order` binds `order`); an import MAY give the module another name (`import domain/order as ord`), and MAY bring names with it that are then used without the module (`import domain/order with Order, confirm`), or both (`import domain/order as ord with Order`). An import with names also binds the module's own name, so `order.replay` works after `import domain/order with Order`. A long list of names goes on after `with` or after a `,` at the end of a line. If two imports, or an import and a declaration, give the same name, it is a compile-time error; use an alias." };
    /// `MOD-24`
    pub const MOD_24: Self = Self { id: "MOD-24", text: "**Looking up names:** Local variables come first, then the module's own declarations and imports, then the prelude. A local variable therefore hides a module of the same name: after `let order = ...`, `order.total` is a field. Types, effects, and traits share one namespace within a module." };
    /// `MOD-29`
    pub const MOD_29: Self = Self { id: "MOD-29", text: "**No duplicate names:** Names SHALL be unique among the declarations of a module, the fields of a record or variant, the variants of a type, the operations of an effect, the functions of a trait or implementation, the parameters and the type parameters of a declaration, and the variables of a pattern. The alternatives of an or-pattern are separate patterns (`[EXP-13]`)." };
    /// `MOD-09`
    pub const MOD_09: Self = Self { id: "MOD-09", text: "Wildcard imports (`import domain/order with *`) are NOT permitted; every unqualified symbol in scope SHALL be explicitly named." };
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
    pub const MOD_17: Self = Self { id: "MOD-17", text: "An opaque type MAY selectively forward trait implementations from its underlying type via `deriving (Trait1, Trait2)`, provided the underlying type implements those traits. A trait with a function that gives out a `Self` value SHALL NOT be forwarded, because it could create values that skip the module's checks. Such a function returns one, alone or inside another type (e.g., `Add`), fails with one, or calls a function that it was given with one." };
    /// `MOD-21`
    pub const MOD_21: Self = Self { id: "MOD-21", text: "**Decoding opaque types:** An opaque type derives `Decode` by naming a validating function from its own module. The function returns `Name`, and its only effect is `Fail[X]`, where `X` implements `Display`. Its one parameter is the wrapped type, or the opaque type itself if that is a record or sum type. If it fails, decoding fails with that error. With `Codec(parse)`, the function belongs to `Decode`. Plain `Decode` or `Codec` on an opaque type is a compile-time error, and so is a function after `Decode` on any other type. `Encode` needs no function: an opaque type around another passes it on (`[MOD-17]`), and for a record or sum type it is written as for other types.\n```ml\npub opaque type Email = String deriving (Eq, Encode, Decode(parse))\n\npub fn parse(text: String) -> Email does Fail[EmailError] {\n  if text.contains(\"@\") { Email(text) } else { Fail.raise(MissingAt) }\n}\n```" };
    /// `MOD-18`
    pub const MOD_18: Self = Self { id: "MOD-18", text: "Opaque types SHALL NOT implicitly coerce to or from their underlying type across module boundaries." };
    /// `MOD-19`
    pub const MOD_19: Self = Self { id: "MOD-19", text: "A small prelude is imported into every module. It contains exactly:\n- **Types:** the primitive types, `Option`, `Result`, `Ordering`, `List`, `Array`, `Map`, `Set`, and `Range`, with the variants of `Option` and `Result`.\n- **Effect:** `Fail`.\n- **Traits:** `Eq`, `Ord`, `Debug`, `Display`, `Iter`, and the operator traits `Add`, `Sub`, `Mul`, `Div`, `Rem`, and `Neg`.\n- **Bound for effects:** `NoFail` (`[EFF-45]`).\n- **Functions:** `panic` and `assert`.\n\nThe standard library has a module for each type and its functions, such as `std/list` and `std/option`. So `items.map(f)` works without an import (`[EXP-39]`). Types that are built into the language have one as well, such as `std/i32`, `std/string`, and `std/array`." };
    /// `MOD-20`
    pub const MOD_20: Self = Self { id: "MOD-20", text: "No I/O, clock, randomness, or environment effects SHALL exist in the prelude or as ambient globals." };
    /// `MOD-22`
    pub const MOD_22: Self = Self { id: "MOD-22", text: "`test \"name\" { ... }` declares a test at the top level of any module. Names SHALL be unique within a module. Tests can use private items of their own module and are left out of normal builds.\n```ml\ntest \"parse rejects text without @\" {\n  assert(try parse(\"anna\") == Err(MissingAt))\n}\n```" };
    /// `MOD-23`
    pub const MOD_23: Self = Self { id: "MOD-23", text: "A test fails if it panics or if a `Fail` reaches the end of the test unhandled; otherwise it passes. `assert(condition)`, in the prelude, panics when the condition is false. The message of that panic says that an assertion does not hold, and on the next line gives the path of the file in its package, the line of the call, and the call as it is written. If the condition is a comparison with `==`, `!=`, `<`, `<=`, `>`, or `>=` whose operands have a type that implements `Debug`, the message ends with the `Debug` text of the two operands, `left` and `right`, each on its own line. The operands are still evaluated once each, in the order of the code. All effects other than `Fail` SHALL be handled inside the test. The test runner, which is not part of the program, notices the panic and goes on with the next test. A test is over only when the timers that it started through foreign code are over, and a panic in a function that foreign code calls until then is a panic of the test. A test whose timers are not over after 5 seconds fails, and its timers are stopped." };
    /// `MOD-30`
    pub const MOD_30: Self = Self { id: "MOD-30", text: "**Expecting a panic:** `assert_panics(body)` of `std/testing` runs `body`, a function without parameters, and gives the message of the panic that ends it, as a `String`, with the line of its place after it as `[MODE-26]` says. So a test can check what a function does when its caller makes a mistake:\n```ml\nimport std/testing with assert_panics\n\ntest \"an index outside of the array stops the program\" {\n  let items = [1, 2, 3]\n  assert(assert_panics { items[9] }.contains(\"no element at position 9\"))\n}\n```\n- Its type is `fn assert_panics[T, E](body: fn() -> T does E) -> String does E`, so the effects of `body` are those of the call. A `Fail` that `body` raises is not a panic: it goes on to the handler around the call, and `assert_panics` gives nothing.\n- If `body` does not panic, `assert_panics` panics itself, with a message that says so and the place of the call, so the test fails (`[MOD-23]`).\n- A panic ends `body` as it ends a program (`[MODE-26]`): the `defer` expressions that are pending inside `body` do not run, no `handle` or `try` inside `body` sees it, and nothing in `body` can catch it, except another `assert_panics`. Only the call of `assert_panics` stops it, and the code after the call goes on as in any test: values that `body` changed stay changed, and the `defer` expressions and handlers around the call work as always.\n- A panic in a task that `body` starts in a scope inside of `body` ends that scope and is then the panic of `body` (`[EFF-22]`). The same holds under `async.simulate` inside of `body`, and `assert_panics` may also be inside of `async.simulate`. A panic of a task that `body` did not start is not caught by it.\n- Only the code of a test can call `assert_panics`: the body of a `test` (`[MOD-22]`) and the code of a test file (`[MOD-03]`), which are both left out of a program. Anywhere else it is a compile-time error, so a program still cannot catch a panic." };
    /// `TYP-01`
    pub const TYP_01: Self = Self { id: "TYP-01", text: "Signed integers: `i8`, `i16`, `i32`, `i64`; unsigned integers: `u8`, `u16`, `u32`, `u64`, `usize`." };
    /// `TYP-02`
    pub const TYP_02: Self = Self { id: "TYP-02", text: "Floating-point types: `f32`, `f64` (IEEE 754 binary32 and binary64)." };
    /// `TYP-03`
    pub const TYP_03: Self = Self { id: "TYP-03", text: "Scalar & text primitives: `Bool` (`true | false`), `Char` (Unicode scalar value), `String` (immutable UTF-8)." };
    /// `TYP-04`
    pub const TYP_04: Self = Self { id: "TYP-04", text: "Special types:\n- `Unit` (written `()`): single-inhabitant type for expressions that produce no value.\n- `Never`: uninhabited bottom type for diverging expressions (`panic`, `return`, `break`, effect operations returning `Never`); `Never` unifies with any expected type. It implements `Display` and `Debug`, whose functions are never called, because there is no value of it." };
    /// `TYP-06`
    pub const TYP_06: Self = Self { id: "TYP-06", text: "Record types are nominal and declared with `type Name = { field: Type, ... }`." };
    /// `TYP-07`
    pub const TYP_07: Self = Self { id: "TYP-07", text: "Records are immutable by default; `{ expr with field: val }` produces a new record copying all unspecified fields from `expr`." };
    /// `TYP-09`
    pub const TYP_09: Self = Self { id: "TYP-09", text: "Tuples `(T1, T2, ...)` are structural, fixed-length product types; 1-tuples are not distinct from `T1`." };
    /// `TYP-10`
    pub const TYP_10: Self = Self { id: "TYP-10", text: "Sum types are nominal and declared with `type Name[T] = Variant1(...) | Variant2 { ... }`." };
    /// `TYP-11`
    pub const TYP_11: Self = Self { id: "TYP-11", text: "Variants MAY carry zero payload, positional fields, or labeled fields." };
    /// `TYP-40`
    pub const TYP_40: Self = Self { id: "TYP-40", text: "**Writing variants:** Where the expected type is known, a variant is written by name alone, both in patterns and in expressions: `match status { Open => ... }`. The same holds inside the module that declares it, if only one type there has a variant of that name, and for the variants of `Option` and `Result` (`[MOD-19]`). Elsewhere it is written with its type: `Status.Open`. Importing a type does not import its variants.\n- If a type that is created by its own name, such as a record, has the same name as the variant, the name alone means that type. A trait, an effect, or another type of the same name does not hide the variant, because none of them is a value: where `Msg` is expected, `Add` is the variant `Msg.Add`, although the prelude has a trait `Add`.\n- In a call, an argument that is such a variant, or an array or tuple that contains one, is checked after the other arguments and before closures (`[TYP-41]`) if the type of its parameter is not known yet, so `play(0, [Go], app.step)` finds the type of `Go` from `app.step`. In an array, such elements are checked after the others. A closure whose parameter types are all written gives them to its parameter before such variants are checked, and only its body waits until last, so `one(Go, fn(_: A) 1)` finds the type of `Go` as well.\n- The effects of a call find the type of such a variant as well. Before the variants among the arguments and the closures are checked, each effect of the called function is compared with the effects that the code around the call can have (`[EFF-06]`). If exactly one of those has the same name, and the type arguments of the two can be the same, they are the same: with `fn on_click[M](message: M) -> Unit does Page[M]`, `on_click(Save)` in a function with `does Page[Msg]` finds that `Save` is a `Msg`. If several have the name, as in `does Page[A], Page[B]`, nothing is decided there, and `[EFF-07]` compares the rows later.\n- The effects that the code around a call can have are those of the function, closure, or block after a call that it is in, and those that a `handle` around it catches. For a closure that is an argument, they include those that the variable for more effects in the type of its parameter stands for, which can only be effects that the code around that call can have: with `fn section[M, E](title: String, body: fn() -> Unit does (Ui[M], E)) -> Unit does Ui[M], E`, `section(\"New\") { action(\"Add\", Add) }` in a function with `does Ui[Msg]` finds that `M` is `Msg` before the block is checked, and then that `Add` is a `Msg`. A test can only fail besides them (`[MOD-23]`). If the effects are not all known, as for a closure that is not an argument and has no written effects, or for a `handle` that does not write the type arguments of the effect it catches, nothing is decided.\n- This happens when the call is checked, so the statements after it use what it found: with `fn tree[M, E](body: fn() -> Unit does (Page[M], E)) -> Html[M] does E`, `let shown = tree(fn() view())` where `view` has `does Page[Msg]` makes `shown` an `Html[Msg]`, and `click(shown) == Some(Save)` in the next statement finds the type of `Save`. Statements that come later never decide the type of a variant in an earlier one." };
    /// `TYP-13`
    pub const TYP_13: Self = Self { id: "TYP-13", text: "Type aliases (`type Alias = ExistingType`) are transparent and interchangeable with their target; use `opaque type` per `[MOD-13]` for nominal abstraction. The variants of the target are written after the alias as after the target, as in `Alias.Open`. A message that says which type is expected names an alias without type arguments as the code writes it, as in \"should be `Card` (which is `View`)\"." };
    /// `TYP-14`
    pub const TYP_14: Self = Self { id: "TYP-14", text: "Parametric polymorphism uses square brackets (`fn swap[A, B](pair: (A, B)) -> (B, A)`)." };
    /// `TYP-15`
    pub const TYP_15: Self = Self { id: "TYP-15", text: "Type inference is bidirectional Hindley-Milner: local `let` bindings, closures, and expressions are inferred without annotations." };
    /// `TYP-41`
    pub const TYP_41: Self = Self { id: "TYP-41", text: "A local `let` binding SHALL NOT be generic: a closure such as `fn(x) x` gets one concrete type from its uses. If a type cannot be determined, the compiler asks for an annotation. In a call, closures are checked after all other arguments, so `items.map(|item| item.price)` knows the type of `item`." };
    /// `TYP-16`
    pub const TYP_16: Self = Self { id: "TYP-16", text: "Top-level `fn` declarations SHALL specify explicit parameter types, return types, and effect clauses (omitting the effect clause denotes purity). Top-level `let` declarations SHALL specify an explicit type." };
    /// `TYP-17`
    pub const TYP_17: Self = Self { id: "TYP-17", text: "Implicit type conversions or numeric widening (e.g., `i32` to `i64`, `i64` to `f64`) are NOT permitted; conversions SHALL be explicit. When a number without a suffix has the wrong type for this reason, and other code decided its type, such as a parameter that it was passed to before, the message points at that code." };
    /// `TYP-18`
    pub const TYP_18: Self = Self { id: "TYP-18", text: "A typed hole (`?name`) unifies with the expected type in checking mode (or a fresh type variable in inference mode) and emits a non-fatal diagnostic reporting the expected type, active effects, and in-scope bindings." };
    /// `TYP-19`
    pub const TYP_19: Self = Self { id: "TYP-19", text: "Traits define ad-hoc polymorphic interfaces: `trait Eq { fn eq(self, other: Self) -> Bool }`." };
    /// `TYP-20`
    pub const TYP_20: Self = Self { id: "TYP-20", text: "Generic type parameters MAY carry trait bounds: `fn dedup[T: Ord + Debug](xs: List[T]) -> List[T]`.\n- A type or an effect MAY have them as well: `type Sorted[T: Ord] = { items: Array[T] }`. Every place that names `Sorted[X]`, and every value of it that is created, SHALL meet them, so `X` has to implement `Ord`. A declaration that has a `Sorted[T]` does not get `T: Ord` from it, and writes the bound itself, as in `fn smallest[T: Ord](of: Sorted[T]) -> Option[T]` or `impl[T: Ord] Debug for Sorted[T]`. `deriving` keeps the bounds of the type." };
    /// `TYP-21`
    pub const TYP_21: Self = Self { id: "TYP-21", text: "Trait implementations (`impl Trait for Type { ... }`) SHALL obey the **orphan rule** to preserve global coherence: either `Trait` or `Type` SHALL be defined in the current package." };
    /// `TYP-22`
    pub const TYP_22: Self = Self { id: "TYP-22", text: "Two implementations of the same trait SHALL NOT be able to apply to the same type. This includes generic ones: `impl[T] Show for List[T]` and `impl Show for List[i32]` conflict." };
    /// `TYP-23`
    pub const TYP_23: Self = Self { id: "TYP-23", text: "Operators call prelude traits: `+ - * / %` call `Add`, `Sub`, `Mul`, `Div`, and `Rem`; unary `-` calls `Neg`; `==` and `!=` call `Eq`; `<`, `<=`, `>`, and `>=` call `Ord`. Both operands SHALL have the same type. `&&`, `||`, and `!` work only on `Bool`." };
    /// `TYP-34`
    pub const TYP_34: Self = Self { id: "TYP-34", text: "**Associated types:** A trait MAY declare types that each implementation chooses. They are written `Self.Item` inside the trait and `I.Item` for a type parameter `I`. A bound MAY fix one: `fn total[I: Iter[Item = i32]](items: I) -> i32`. The fields of a record, a type with variants, or an `opaque` type MAY have such types, as in `type Firsts[I: Iter] = { first: Option[I.Item] }`. Where the type argument is known, the field has the type that its implementation chooses, so a `Firsts[Array[i32]]` has a `first` of type `Option[i32]`.\n```ml\ntrait Iter {\n  type Item\n  type State\n  fn start(self) -> Self.State\n  fn next(self, state: Self.State) -> Option[(Self.Item, Self.State)]\n}\n```" };
    /// `TYP-35`
    pub const TYP_35: Self = Self { id: "TYP-35", text: "**Conditional implementations:** An implementation MAY put bounds on its type parameters: `impl[T: Eq] Eq for List[T] { ... }`. `deriving` adds these bounds automatically. Bounds apply only to type parameters, so looking for an implementation always ends. For the same reason, `deriving` cannot ask for a trait of a type such as `I.Item`: a field of such a type needs a bound that fixes it, as in `type Totals[I: Iter[Item = i32]]`, or the implementation is written by hand for the types that need it." };
    /// `TYP-36`
    pub const TYP_36: Self = Self { id: "TYP-36", text: "**Required traits and default methods:** `trait Ord: Eq { ... }` requires every type that implements `Ord` to implement `Eq`. A trait function MAY have a body, which is used when an implementation leaves the function out. A required trait MAY fix an associated type, as a bound does (`[TYP-34]`): with `trait Numbers: Iter[Item = i32]`, a type implements `Numbers` only if its `Item` is `i32`, and for `T: Numbers`, `T.Item` is `i32`. The type MAY contain `Self` and its associated types, as in `trait Pairs: Iter[Item = (Self.Key, Self.Key)]`. Two bounds SHALL NOT fix the same type differently, also through the traits that they require." };
    /// `TYP-37`
    pub const TYP_37: Self = Self { id: "TYP-37", text: "**Functions without `self`:** A trait MAY contain functions without a `self` parameter. They are called on the type: `T.decode(input)`." };
    /// `TYP-38`
    pub const TYP_38: Self = Self { id: "TYP-38", text: "Traits SHALL NOT have type parameters of their own, and type parameters SHALL stand for complete types, not for generic types such as `List` without its argument. Both MAY be reconsidered after v1." };
    /// `TYP-24`
    pub const TYP_24: Self = Self { id: "TYP-24", text: "Types MAY automatically generate implementations for standard traits via `deriving (Eq, Ord, Debug)`. `Encode` and `Decode` of `std/json` can be derived too (`[TYP-39]`). `Display` is written by hand, because text for people cannot be generated, but an opaque type MAY forward it." };
    /// `TYP-25`
    pub const TYP_25: Self = Self { id: "TYP-25", text: "Deriving a trait on a record or sum type succeeds if and only if all of its field and payload types implement that trait. Derived `Ord` compares fields in declaration order, and variants by their position." };
    /// `TYP-27`
    pub const TYP_27: Self = Self { id: "TYP-27", text: "Opaque types MAY forward traits via `deriving (...)` per `[MOD-17]` without exposing their underlying representation." };
    /// `TYP-28`
    pub const TYP_28: Self = Self { id: "TYP-28", text: "`Option[T]` (`Some(T) | None`) replaces `null` across the entire language and standard library." };
    /// `TYP-29`
    pub const TYP_29: Self = Self { id: "TYP-29", text: "`Result[T, E]` (`Ok(T) | Err(E)`) holds a success or a failure as a value. Functions that can fail use the effect `Fail` instead (`[EFF-40]`)." };
    /// `TYP-30`
    pub const TYP_30: Self = Self { id: "TYP-30", text: "Standard collections are immutable values. Their costs are part of their definition:\n\n| Type | Structure | Cheap operations |\n|---|---|---|\n| `Array[T]` | Contiguous memory. `[a, b]` creates one. | Reading by index |\n| `List[T]` | Linked list. `[a, b]` creates one where a list is expected (`[EXP-49]`). | Adding and removing at the front |\n| `Map[K, V]`, `Set[T]` | Balanced tree, where keys implement `Ord` | Finding, adding, and removing, all in logarithmic time |\n\n`Map` and `Set` are iterated in key order, so results are the same on every run and target, and equal maps always behave the same." };
    /// `TYP-32`
    pub const TYP_32: Self = Self { id: "TYP-32", text: "**No Polymorphic Recursion:** A generic function, type, or effect row SHALL NOT refer to itself with ever-growing type arguments, directly or through others. For example, `type Nested[T] = End | More(T, Nested[(T, T)])` is a compile-time error, because it would need infinitely many copies." };
    /// `TYP-33`
    pub const TYP_33: Self = Self { id: "TYP-33", text: "**No Trait Objects in v1:** Dynamic trait dispatch (`dyn Trait`) is NOT included in v1; runtime polymorphism SHALL be expressed using closures or algebraic effects." };
    /// `TYP-43`
    pub const TYP_43: Self = Self { id: "TYP-43", text: "**Overflow:** Integer arithmetic whose result does not fit its type panics. The functions `wrapping_add`, `saturating_add`, and `checked_add` (which returns an `Option`), and their equivalents for the other operators, choose a different behavior. `checked_div` and `checked_rem` also return `None` if the divisor is zero. Division and remainder have no wrapping or saturating function." };
    /// `TYP-44`
    pub const TYP_44: Self = Self { id: "TYP-44", text: "**Division:** Integer `/` rounds toward zero, and the result of `%` has the sign of the left operand. Dividing by zero panics." };
    /// `TYP-45`
    pub const TYP_45: Self = Self { id: "TYP-45", text: "**`usize`:** Used for sizes and indices. It holds 0 to 2^53 - 1 on every target, so it is exact on JS as well." };
    /// `TYP-46`
    pub const TYP_46: Self = Self { id: "TYP-46", text: "**Conversions:** `to_i64()` and similar functions exist only where every value fits. Otherwise the function is `try_to_i32()` and returns an `Option`. Float to integer drops the fraction. Integer to float, where precision can be lost, is `round_to_f64()`. `f64` to `f32` is `round_to_f32()`, which gives the nearest `f32` as IEEE 754 rounds: a number beyond the largest `f32` becomes infinity, and `NaN` stays `NaN`. Each number type has exactly one of these three functions for each other number type. If a program asks for one that a type does not have, such as `to_i32()` for a `usize`, the message names the one that it has and says why." };
    /// `TYP-47`
    pub const TYP_47: Self = Self { id: "TYP-47", text: "**Floats:** Arithmetic follows IEEE 754. Comparison does not, so that `x == x` always holds and floats can be sorted and used as keys: `NaN` equals itself and is greater than every other number, and `-0.0` equals `0.0`. Functions such as `sin` MAY differ between targets in the last digits." };
    /// `TYP-53`
    pub const TYP_53: Self = Self { id: "TYP-53", text: "**Reading numbers:** Each type for whole numbers has a function `parse(text: String)`, such as `i32.parse(\"-12\")`. The text consists of an optional `-` and decimal digits, and nothing else. Other text fails with `ParseError.NotANumber`, and a number that does not fit the type with `ParseError.OutOfRange`. `ParseError` is in `std/number`. `f32.parse` and `f64.parse` read the same text, which can go on with `.` and more digits, and then with `e` or `E`, an optional `+` or `-`, and digits: `-1.5`, `2.5e-3`. The result is the nearest number of the type, and a number that is too large for the type fails with `OutOfRange`." };
    /// `TYP-57`
    pub const TYP_57: Self = Self { id: "TYP-57", text: "**Numbers of characters:** `code()` gives the Unicode scalar value of a `Char` as a `u32`: `'a'.code()` is 97. `Char.from_code(n)` gives the character with that value, or `None` if there is none: for numbers above `0x10FFFF`, and for those from `0xD800` to `0xDFFF`. `is_digit()` says whether a character is one of `0` to `9`." };
    /// `TYP-58`
    pub const TYP_58: Self = Self { id: "TYP-58", text: "`Option` has the functions `is_some()` and `is_none()`, and `Result` has `is_ok()` and `is_err()`. Each gives a `Bool`." };
    /// `TYP-59`
    pub const TYP_59: Self = Self { id: "TYP-59", text: "**Working with options and results:** A function that takes a function passes on its effects.\n- `Option[T]` has `map(change)`, `and_then(next)` for a function that gives an `Option` itself, `filter(condition)`, `or(other)` for another `Option` if this one is `None`, `or_else(make)` for a function that gives another `Option` only if this one is `None`, `unwrap_or(default)`, `unwrap_or_else(make)`, `ok_or(error)`, which gives a `Result`, `ok_or_else(make)`, which gives a `Result` with the error that `make` gives, `flatten()` for an `Option[Option[T]]`, `zip(other)` for a pair if both are `Some`, `or_fail(error)`, which gives the value or fails with `error` (`does Fail[E]`), and `to_array()` with no element or one.\n- `Result[T, E]` has `map(change)`, `map_err(change)`, `and_then(next)`, `or(other)` for another `Result` if this one is `Err`, `or_else(next)`, where `next` gets the error and gives a `Result` whose error type may differ, `unwrap_or(default)`, `unwrap_or_else(make)`, where `make` gets the error, `ok()` and `err()`, which give an `Option`, and `or_fail()`, which gives the value or fails with the error (`does Fail[E]`): it is the opposite of `try`.\n- `expect(message)` of both gives the value, and panics with the message if there is none. It is for a value that can only be missing through a bug." };
    /// `TYP-60`
    pub const TYP_60: Self = Self { id: "TYP-60", text: "**Working with arrays and lists:** `Array[T]` and `List[T]` have the same functions, and each gives its own kind back. A function that takes a function passes on its effects, and calls it for the elements in their order.\n- Asking: `len()`, `is_empty()`, `first()`, `last()`, `find(condition)`, `find_map(change)` for the first value that `change` gives as `Some`, `position(condition)` for the place of the first element that fits, `any(condition)`, `all(condition)`, and `count(condition)`. With `T: Eq`: `contains(item)`. With `T: Ord`: `min()` and `max()`, which give an `Option`, and `min_by(compare)` and `max_by(compare)` for a function that gives an `Ordering` and has no effects, with the first one of several that are equal.\n- New ones: `map`, `filter`, `filter_map(change)` for a function that gives an `Option`, `flat_map(change)` for a function that gives several elements, `flatten()` for an array of arrays or a list of lists, `partition(condition)` for a pair of those that fit and those that do not, `concat(others)`, `reverse()`, `take(count)` and `skip(count)`, which give fewer elements if there are not enough, `zip(others)` for pairs up to the end of the shorter one, `enumerate()` for pairs of a place and an element, and `join(separator)` for an array or list of `String`.\n- Order: `sort()` with `T: Ord`, `sort_by(compare)` for a function that gives an `Ordering` and has no effects, and `sort_by_key(key)` with `K: Ord` for a function that gives a key and has no effects. Elements that are equal, or whose keys are equal, keep their order.\n- Only arrays: `push(item)` for an array with one more element at the end, `set(position, item)` for an array with one element replaced, which panics if the position is not in the array, and `slice(from, to)` for the elements from `from` up to, but not including, `to`. `slice` panics if `from` is larger than `to`, or `to` larger than the length.\n- `fold(start, combine)` combines all elements into one value, and `sum()` with `T: Add` adds them all, or gives `None` if there are no elements." };
    /// `TYP-61`
    pub const TYP_61: Self = Self { id: "TYP-61", text: "**Working with maps and sets:** The elements of a `Map` and of a `Set` are in the order of their keys, in every function and when they are iterated. If two keys are equal by `Ord`, the one that was there first stays, and for a set that is the element of the set that the function is called on.\n- `Map[K, V]` has `Map.from_array(pairs)`, where a later pair with the same key wins, `get_or(key, default)`, `get_or_else(key, make)`, `update(key, change)` where `change` gets an `Option` and gives the new value, `map_values(change)`, `filter(condition)` and `fold(start, combine)`, whose functions get the key and the value, `merge(other)`, where `other` wins for a key that both have, `merge_with(other, combine)` where `combine(mine, theirs)` gives the value for a key that both have, and `first()` and `last()` for the pair with the smallest and the largest key.\n- `Set[T]` has `Set.from_array(items)`, `union(other)`, `intersection(other)`, `difference(other)` for the elements that `other` does not have, `is_subset(other)`, `is_disjoint(other)`, `map(change)`, `filter(condition)`, `fold(start, combine)`, `first()`, and `last()`.\n- Both implement `Debug` with text that looks like the code that creates them (`[TYP-50]`), with the elements in their order: `Map.from_array([(1, \"a\"), (2, \"b\")])` and `Set.from_array([1, 2])`." };
    /// `TYP-54`
    pub const TYP_54: Self = Self { id: "TYP-54", text: "**Exact numbers:** `Decimal` in `std/decimal` is a number with decimal places that is exact: `0.1 + 0.2 == 0.3`. It has no largest value. It implements `Add`, `Sub`, `Mul`, `Neg`, `Eq`, `Ord`, `Display`, and `Debug`, and not `Div`, because a division such as `1 / 3` has no exact result." };
    /// `TYP-55`
    pub const TYP_55: Self = Self { id: "TYP-55", text: "A `Decimal` has one form: zeros at the end are not kept, so `1.50` and `1.5` are the same value, and `decimal_places()` of both is 1. `Decimal.parse(text)` reads an optional `-`, digits, and optionally `.` and more digits, and fails with `ParseError.NotANumber` for other text. `Decimal.zero()` is 0, and `Decimal.from(n: i64)` is a whole number. `Display` gives the shortest text, such as `1.5`. `with_places(n)` gives text with exactly `n` decimal places, such as `1.50`, and fails with `DecimalError.TooManyPlaces` if the value has more." };
    /// `TYP-56`
    pub const TYP_56: Self = Self { id: "TYP-56", text: "**JSON values:** `std/json` has the type `Json` with the variants `Null`, `Boolean(Bool)`, `Number(f64)`, `Text(String)`, `List(Array[Json])`, and `Object(Array[(String, Json)])`. `Json.parse(text)` fails with `DecodeError`, and `to_text()` gives the text without spaces, with the fields in their order. The trait `Encode` has `fn encode(self) -> Json`, and `Decode` has `fn decode(json: Json) -> Self does Fail[DecodeError]`. `DecodeError` has the place in the input and the problem. `json.encode_text(value)` and `json.decode_text(text)` go from a value to text and back. A `Number` that is not finite has no JSON and is written as `null`; `-0` keeps its sign. Both traits also have `is_text()`, which is true for `String` and decides the form of a `Map`, and `can_be_null()`, which is true for `Unit`, `Json`, and `Option` and decides the form of `Some(x)` (`[TYP-26]`). Both are false unless an implementation says otherwise." };
    /// `TYP-26`
    pub const TYP_26: Self = Self { id: "TYP-26", text: "**JSON format:** `Encode` and `Decode` use this format, which SHALL be identical on all targets. Changing it is a breaking change to the language.\n\n| Type | JSON |\n|---|---|\n| `i8`–`i32`, `u8`–`u32`, `usize` | number |\n| `i64`, `u64` | string of decimal digits |\n| `f32`, `f64` | number, or one of the strings `\"NaN\"`, `\"Infinity\"`, `\"-Infinity\"` |\n| `Bool`, `String`, `Char` | boolean, string, string |\n| `Decimal` | string, such as `\"12.5\"` |\n| `Time` | string, such as `\"2026-12-18T19:31:52.004Z\"` (`[PRG-14]`) |\n| `Unit` | `null` |\n| Record | object with the field names |\n| Variant without payload | `{\"type\": \"Open\"}` |\n| Variant with labeled fields | `{\"type\": \"Placed\", \"id\": 1}` |\n| Variant with positional fields | `{\"type\": \"Paid\", \"values\": [1, 2]}` |\n| Tuple, `Array`, `List`, `Set` | array |\n| `Map` | object if the keys are `String`, otherwise an array of pairs |\n| `None` | `null` |\n| `Some(x)` | `x`, or `{\"some\": x}` if values of its type can themselves be `null` |\n\nA labeled field cannot be called `type`, because that is a keyword, so names never collide. Decoding an `i64` or a `u64` also accepts a whole number from -(2^53 - 1) to 2^53 - 1, because a reader of JSON keeps such a number exactly; a larger number is refused, because a reader may have rounded it." };
    /// `TYP-42`
    pub const TYP_42: Self = Self { id: "TYP-42", text: "**Decoding limits:** Reading JSON SHALL limit how deep lists and objects are inside of each other to 128, and reject objects with duplicate field names. Errors SHALL say where in the input the problem is: the position of the character for text that is not JSON, and a path such as `items[3].price` for JSON that does not fit a type." };
    /// `TYP-39`
    pub const TYP_39: Self = Self { id: "TYP-39", text: "**Derived JSON:** `deriving (Encode, Decode)` writes the implementations for a record or a sum type. After `deriving`, the names `Encode` and `Decode` mean the traits of `std/json`, also without an import, unless the module has such a name of its own. `Codec` after `deriving` stands for both. Every type inside needs the trait too, and a type parameter gets it as a bound. When decoding a record, a missing field of type `Option[T]` becomes `None`; any other missing field is an error. Fields that the type does not declare are ignored. Variants that the type does not declare are an error. An opaque type follows `[MOD-21]`." };
    /// `TYP-48`
    pub const TYP_48: Self = Self { id: "TYP-48", text: "**Bits:** Bit operations are functions (`bit_and`, `bit_or`, `bit_xor`, `bit_not`, `shift_left`, `shift_right`). Shifting by the type's width or more panics." };
    /// `TYP-49`
    pub const TYP_49: Self = Self { id: "TYP-49", text: "`String` has no `len()` and cannot be indexed, because both are ambiguous for Unicode text. It offers `byte_len()`, `chars()`, `to_bytes()` for its bytes in UTF-8, and search and split functions. `String.from_bytes(bytes)` returns the text for bytes that are UTF-8, and `None` for others. Strings are compared by Unicode scalar values, on JS as well." };
    /// `TYP-62`
    pub const TYP_62: Self = Self { id: "TYP-62", text: "**More functions of text and characters:** `repeat`, `pad_start`, `pad_end`, and `join` panic, and say that the text is too long, if the result would have more than 2^28 units of its encoding on the target. A text that gets too long in another way, such as with `${...}` in a loop, panics with the same words, at a length that depends on the target.\n- `to_upper()` and `to_lower()` give the text in capital and in small letters, by the rules of Unicode that do not depend on a language. One character can become several: `\"ß\".to_upper()` is `\"SS\"`.\n- `strip_prefix(start)` and `strip_suffix(end)` give the text without that part, or `None` if it is not there.\n- `char_count()` is the number of characters. `take(count)` and `skip(count)` give the first characters and the rest. `pad_start(count, fill)` and `pad_end(count, fill)` add the character `fill` until the text has `count` characters, and change nothing if it already has them.\n- A `Char` has `is_whitespace()`, which is true for what `trim` removes, `is_ascii_letter()` for `a` to `z` and `A` to `Z`, and `to_digit()`, which gives `Some` with the number for `0` to `9`." };
    /// `TYP-50`
    pub const TYP_50: Self = Self { id: "TYP-50", text: "`Display` produces text for people and `Debug` for developers. The `Display` text of a whole number is its decimal digits, with `-` before a negative one. That of a floating-point number is the shortest one that gives the same number and has a `.` or an exponent, such as `1.0`, `0.1`, or `1e21`. Numbers of 10^21 and more, and those below 10^-6, have an exponent. The others are `NaN`, `Infinity`, and `-Infinity`. That of a `Bool` is `true` or `false`, and a `Char` or `String` is its own text. `Debug` text looks like the code that creates the value, such as `Order { id: 1, name: \"a\" }`, `Circle(1)`, or `[1, 2]`. A `String` is in quotes there, with the escapes of `[LEX-16]`, and a `Char` as in `[LEX-15]`." };
    /// `EFF-01`
    pub const EFF_01: Self = Self { id: "EFF-01", text: "An effect defines a named set of abstract operations:\n`effect Http { fn get(url: String) -> String }`" };
    /// `EFF-02`
    pub const EFF_02: Self = Self { id: "EFF-02", text: "Effects MAY be parameterized by types (e.g., `effect Fail[E] { fn raise(err: E) -> Never }`, `effect State[S] { fn get() -> S; fn put(s: S) -> Unit }`).\n- An operation MAY also have type parameters of its own, with bounds as a function has them. A call finds them as it does for a function:\n  ```ml\n  effect Store {\n    fn put[T: Debug](key: String, value: T) -> Unit\n    fn pick[T](items: Array[T]) -> Option[T]\n  }\n  ```\n- A clause for such an operation works for every type. In the clause, each of these type parameters is a type that is not known, and only its bounds say what can be done with its values. Such a value can be passed to `resume` and to other functions, but it SHALL NOT leave the clause in another way, such as in a variable from outside or as the result of the `handle`, because the type is another one in each call." };
    /// `EFF-03`
    pub const EFF_03: Self = Self { id: "EFF-03", text: "Effect operations are invoked using qualified syntax (`Http.get(url)`); invoking an operation requires the corresponding effect to be present in the enclosing function's effect row. If the row contains several versions of the effect, such as `State[i32]` and `State[String]`, the argument and expected result types decide which one is meant; if they do not, it is a compile-time error." };
    /// `EFF-44`
    pub const EFF_44: Self = Self { id: "EFF-44", text: "**Operations that can fail:** An operation MAY declare `Fail` in its signature. No other effect is allowed there. The caller then needs `Fail[X]` in its own row and can handle the failure of that one call. In the handler's clause, `resume` takes a `Result`: `resume(Ok(value))` returns normally, and `resume(Err(error))` raises the error where the operation was called.\n```ml\neffect Db { fn query(query: Query) -> Array[Row] does Fail[DbError] }\n```\nWithout this, a clause could only stop everything inside the handler. One failed query would then end a whole server." };
    /// `EFF-04`
    pub const EFF_04: Self = Self { id: "EFF-04", text: "Every function type carries an effect row, written after `does`: `fn send(mail: Mail) -> Unit does Net, Log`. In a function type, several effects go in parentheses (`[GRM-22]`)." };
    /// `EFF-05`
    pub const EFF_05: Self = Self { id: "EFF-05", text: "Omitting `does` denotes a **pure** function, whose effect row is empty. Where an empty row has to be written, it is `does ()`." };
    /// `EFF-06`
    pub const EFF_06: Self = Self { id: "EFF-06", text: "A pure function SHALL NOT invoke any effect operation, perform ambient I/O, or call an effectful function unless all of its effects are locally handled inside the function body.\n- A pure function always gives the same result for the same arguments, except that it MAY panic or run forever.\n- The compiler MAY reorder, share, or skip pure calls only if the program's effects and panics stay the same and happen in the same order." };
    /// `EFF-07`
    pub const EFF_07: Self = Self { id: "EFF-07", text: "Effect rows are unordered sets: `does Http, Clock` is equivalent to `does Clock, Http`, and duplicate effects collapse. Type arguments are part of an effect's identity: `Fail[i32]` and `Fail[String]` are different effects, and a row MAY contain both. When two rows are compared, and one of them has an effect several times with type arguments that are not known, as in `Fail[A], Fail[B]`, the effects of the other row decide which is which. If they fit in several ways, it is a compile-time error where the two rows meet, as in [EFF-03]. A variable for more effects is one of these ways: `Fail[String], Fail[i32]` fits `Fail[X], E` with either failure as `Fail[X]` and the other one in `E`, so that is an error as well, and a single `Fail[String]` is `Fail[X]`. An implementation for a type with such a row is valid, and the compiler SHALL warn that a type which has the effects with different type arguments cannot use it." };
    /// `EFF-08`
    pub const EFF_08: Self = Self { id: "EFF-08", text: "Higher-order functions MAY be polymorphic over an effect row variable `E`. A row is written either as `E` alone or as `Eff1, Eff2, E`, meaning the named effects plus whatever effects `E` stands for. `E` is declared among the type parameters, which tells it apart from an effect:\n```ml\nfn map[A, B, E](items: List[A], f: fn(A) -> B does E) -> List[B] does E\nfn attempt[T, X, E](f: fn() -> T does (Fail[X], E)) -> Result[T, X] does E\n```\nAt most one row variable MAY appear in a row, and it SHALL come last." };
    /// `EFF-09`
    pub const EFF_09: Self = Self { id: "EFF-09", text: "A function MAY be passed wherever a function with more effects is expected, because it simply does not use the extra ones. In particular, a pure function fits everywhere. A type parameter of the called function that appears only as a type argument of effects in the types of its parameters, as `X` in `fn guard[X: Display, E](f: fn() -> i32 does (Fail[X], E))`, and that the passed function does not decide because it does not have that effect, is `Never`: no value of it is ever made." };
    /// `EFF-10`
    pub const EFF_10: Self = Self { id: "EFF-10", text: "Effect row variables in local closures and function calls SHALL be inferred automatically by the type checker." };
    /// `EFF-45`
    pub const EFF_45: Self = Self { id: "EFF-45", text: "**Effects that cannot fail:** The bound `NoFail` after a row variable allows only effects whose operations can all return. An effect with an operation that returns `Never`, such as `Fail`, is then a compile-time error where the function is used, and so is another row variable without this bound. `NoFail` cannot be implemented, and is only for row variables.\n```ml\nfn with_cleanup[T, E: NoFail](close: fn() -> Unit does E, body: fn() -> T does E) -> T does E {\n  defer close()\n  body()\n}\n```" };
    /// `EFF-37`
    pub const EFF_37: Self = Self { id: "EFF-37", text: "**Naming a set of effects:** `effect App = Db, Clock, Log` gives a row a name. In a row, `App` then stands for its members: `does App, Net` means `does Db, Clock, Log, Net`. Such a name cannot be handled or performed itself, and it SHALL NOT stand for itself, also not through other names." };
    /// `EFF-38`
    pub const EFF_38: Self = Self { id: "EFF-38", text: "**Row parameters of types:** A type MAY have a row as a parameter, as in `type Job[E] = { run: fn() -> Unit does E }`. Each type parameter is either a type or a row, decided by how it is used; using it as both is a compile-time error. A row is passed like a type, with several effects in parentheses (`[GRM-22]`): `Job[Net]`, `Job[(Net, Clock)]`, and `Job[()]` for none. An effect from another module is named with it, as in `Job[net.Net]`. An implementation MAY have row parameters as well: `impl[E] Debug for Job[E]` is one implementation for every row, and a call finds the row from the type. `deriving` puts its bound only on the parameters that are types (`[TYP-35]`), so `type Step[E] = Wait | Work(Job[E]) deriving (Debug)` needs `impl[E] Debug for Job[E]`, and a row parameter needs nothing." };
    /// `EFF-11`
    pub const EFF_11: Self = Self { id: "EFF-11", text: "A `handle` expression intercepts all operations of one or more effects within its body and removes those effects from the resulting effect row:\n```ml\nhandle expr {\n  Eff.op(arg) => resume(value)\n  return v    => v\n}\n```" };
    /// `EFF-12`
    pub const EFF_12: Self = Self { id: "EFF-12", text: "Inside a handler clause, `resume(val)` resumes the suspended computation from the operation site with `val` and evaluates to the final result of the handled block. The handler stays in place for the rest of the computation, so later operations reach it too. Operations performed by a clause itself go to the handlers further out." };
    /// `EFF-39`
    pub const EFF_39: Self = Self { id: "EFF-39", text: "A `handle` expression SHALL have exactly one clause for every operation of each effect it handles. A missing or repeated clause is a compile-time error." };
    /// `EFF-13`
    pub const EFF_13: Self = Self { id: "EFF-13", text: "A handler clause that finishes without calling `resume` **stops** the handled computation: the rest of that computation never runs, its pending `defer` expressions run per `[EXP-33]`, and the `handle` expression then returns the clause's value (e.g., converting `Fail.raise(e)` into `Err(e)`). Any operation MAY be stopped by its handler. An operation that returns `Never` can only be stopped; calling `resume` in its clause is a compile-time error." };
    /// `EFF-14`
    pub const EFF_14: Self = Self { id: "EFF-14", text: "**`resume` at most once:** On every path through a clause, `resume` SHALL be called at most once, because continuing the same code twice would also run its cleanup twice. It SHALL be called directly in the clause: it is not a value, and it SHALL NOT be used in a closure, a loop, or a `defer` expression.\n```ml\nhandle work() {\n  Store.load(id) => if id == 0 { resume(None) } else { resume(find(id)) }   // fine: only one runs\n  Store.ids() => [1, 2].map(fn(id) resume(id))                                // error: in a closure\n}\n```" };
    /// `EFF-16`
    pub const EFF_16: Self = Self { id: "EFF-16", text: "A `handle` block MAY omit the `return v => v` clause; when omitted, the normal return value passes through unchanged." };
    /// `EFF-30`
    pub const EFF_30: Self = Self { id: "EFF-30", text: "**Which handler catches an operation:** An operation goes to the nearest enclosing handler for exactly its effect, including type arguments. A handler only catches effects that the type of its body names:\n- Effects hidden in a row variable `E` pass through the handler, even if `E` turns out to stand for the same effect. To catch an effect of a function parameter, name it in the parameter's type, as in `fn() -> T does (Fail[X], E)`.\n- A handler for an effect that the type of its body does not name is a compile-time error.\n- If the body has several versions of the effect, the clause says which one it catches: `Fail[i32].raise(code) => ...`.\n- A function uses the handlers around the place where it is called, not where it was created.\n```ml\nfn attempt[T, E](f: fn() -> T does E) -> Option[T] does E {\n  handle Some(f()) { Fail.raise(_) => None }   // error: the body does not name Fail\n}\nfn attempt_code[T, E](f: fn() -> T does (Fail[i32], E)) -> Option[T] does E {\n  handle Some(f()) { Fail.raise(_) => None }   // catches only the named Fail[i32]\n}\n```" };
    /// `EFF-17`
    pub const EFF_17: Self = Self { id: "EFF-17", text: "The standard prelude defines `effect Fail[E] { fn raise(err: E) -> Never }`." };
    /// `EFF-40`
    pub const EFF_40: Self = Self { id: "EFF-40", text: "**`Fail` or `Result`:** A function that can fail says so with `Fail` in its effect row. `Result` is for a failure that is kept as a value: stored, sent, or collected. A function SHOULD NOT return a `Result` only to report that it failed.\n```ml\nfn parse(text: String) -> Email does Fail[EmailError]      // can fail\nfn send_all(mails: List[Mail]) -> List[Result[Unit, MailError]] does Net   // collects failures\n```" };
    /// `EFF-19`
    pub const EFF_19: Self = Self { id: "EFF-19", text: "**`try`:** `try expr` catches the failure of `expr`. It gives `Ok(value)` if `expr` succeeds, and `Err(error)` if it raises `Fail[X]`, so its type is `Result[T, X]`. All other effects pass through to the caller.\n```ml\nmatch try parse(text) {\n  Ok(email) => welcome(email)\n  Err(problem) => explain(problem)\n}\n```\n- `try expr` means `handle Ok(expr) { Fail.raise(error) => Err(error) }`. So if the type of `expr` does not name a `Fail`, it is a compile-time error (`[EFF-30]`).\n- If `expr` can raise several kinds of `Fail`, the expected type decides which one is caught, and the others pass through. If it is not known, the compiler asks for an annotation.\n- `try` applies only to the call or block directly after it (`[GRM-11]`). To cover more code, use a block: `try { check(order); save(order) }`." };
    /// `EFF-18`
    pub const EFF_18: Self = Self { id: "EFF-18", text: "**`?`** does the opposite. `expr?`, where `expr` is a `Result[T, X]`, gives the value inside `Ok`, or calls `Fail.raise(error)` for an `Err`. This is its only meaning, also in functions that return a `Result`.\n- It requires `Fail[X]` in the effect row, with exactly the error type `X`. A row may list several, so errors need no conversion. To change one, write `(try load(id)).map_err(explain)?`.\n- To do the same for an `Option`, use `option.or_fail(error)`." };
    /// `EFF-20`
    pub const EFF_20: Self = Self { id: "EFF-20", text: "Code that waits says so with the standard effect `Async` from `std/async`. There are no `async` and `await` keywords: a function that waits is called like any other, and its row names `Async`." };
    /// `EFF-41`
    pub const EFF_41: Self = Self { id: "EFF-41", text: "**Timers:** `Async.sleep(duration)` waits for at least that long, and gives `Unit`. While a program waits, it uses no processor time. A `Duration` is a length of time, from `std/clock`: `Duration.millis(n)` and `Duration.seconds(n)` make one from an `i64`, and a negative one is as long as none. Durations are compared, and added with `+`.\n```ml\nimport std/async with Async\nimport std/clock with Duration\n\nfn retry[T, X](attempts: i32, action: fn() -> T does (Async, Fail[X])) -> T does (Async, Fail[X]) {\n  match try action() {\n    Ok(value) => value\n    Err(error) => if attempts <= 1 {\n      Fail.raise(error)\n    } else {\n      Async.sleep(Duration.seconds(1))\n      retry(attempts - 1, action)\n    }\n  }\n}\n```" };
    /// `EFF-26`
    pub const EFF_26: Self = Self { id: "EFF-26", text: "On the JS target, a function whose effects include `Async` is compiled to a generator that the runtime continues, and a clause that ends in `resume(x)` becomes a direct call. All other functions remain ordinary JS functions, so code that does not wait is no slower. None of this is visible in Asterion source: a function with a row variable, such as `map`, works with a function that waits and with one that does not." };
    /// `EFF-21`
    pub const EFF_21: Self = Self { id: "EFF-21", text: "**Scopes and tasks:** A task is code that runs while other code goes on. Tasks are started inside `async.scope(fn(s) ...)`, and the scope does not end until all of its tasks have ended or been cancelled. `std/async` has:\n```ml\nfn scope[T, E](body: fn(local Scope[E]) -> T does (Async, E)) -> T does (Async, E)\nfn spawn[T, E](scope: local Scope[E], task: kept fn() -> T does (Async, E)) -> Task[T] does Async\nfn start[E](scope: local Scope[E], task: kept fn() -> Unit does (Async, E)) -> Unit does Async\nfn wait[T](task: Task[T]) -> T does Async\n```\n- `spawn` starts a task and gives a `Task[T]`, and `wait` waits for its result. `start` is `spawn` for a task whose result nobody needs.\n- The result of `body` is the result of the scope, once all tasks have ended.\n- A task uses the handlers around `async.scope`, not those around the `spawn` or `start` call.\n- A scope needs the handler of `Async` that the runtime gives to `main`, or the one of `async.simulate`. Under a `handle` for `Async` that the program wrote, `async.scope`, `async.timeout`, and `async.check` panic, because such a handler can only answer `sleep`.\n- Tasks take turns: a task runs until it waits, and then another one runs. Programs SHALL NOT rely on which task goes on first, except where `wait` fixes it." };
    /// `EFF-22`
    pub const EFF_22: Self = Self { id: "EFF-22", text: "Tasks that outlive every scope do not exist. Work that should run as long as the program does belongs in a scope in `main`." };
    /// `EFF-31`
    pub const EFF_31: Self = Self { id: "EFF-31", text: "**What a task may use:** The function of a task SHALL NOT be `local`. A task therefore cannot use `mut` variables or `local` values from outside. Tasks share results by returning them.\n```ml\nlet mut total = 0\nasync.scope(fn(s) {\n  s.start(fn() { total = total + 1 })   // error: total is a mut variable from outside\n})\n```" };
    /// `EFF-35`
    pub const EFF_35: Self = Self { id: "EFF-35", text: "**When a task fails:** If a task raises a `Fail` that is handled outside of the scope, or panics, every other task of the scope is cancelled. Once all of them have run their pending `defer` expressions, the failure goes on from `async.scope` as if the scope had raised it. If several tasks fail, the first failure is the one that goes on. A panic in a `defer` of a task that is being cancelled goes on in place of a `Fail`, because a panic is never dropped. To keep the failure of one task from the others, handle it inside the task, for example with `try`." };
    /// `EFF-36`
    pub const EFF_36: Self = Self { id: "EFF-36", text: "**When cancelling takes effect:** A task that waits is cancelled at once. A task that runs is cancelled at its next operation of `Async`. A long calculation can call `async.check()` to allow it. Cancelling a task stops it as a handler that does not call `resume` stops code (`[EFF-13]`): its pending `defer` expressions run, last one first, and `[EXP-36]` still protects them. A task that is cancelled while another one waits for it makes that `wait` be cancelled too." };
    /// `EFF-46`
    pub const EFF_46: Self = Self { id: "EFF-46", text: "**Time limits:** `async.timeout(limit, body)` gives `Some(result)`, or cancels `body` and gives `None` when the time is up:\n```ml\nfn timeout[T, E](limit: Duration, body: fn() -> T does (Async, E)) -> Option[T] does (Async, E)\n```" };
    /// `EFF-24`
    pub const EFF_24: Self = Self { id: "EFF-24", text: "**Tests:** A test has no effects. `async.simulate(body)` runs code that waits inside of one: tasks take turns in a fixed order, the one that was started first goes first, and `sleep` takes no time, because the clock of the simulation jumps to the next timer. Two runs of the same test therefore do the same.\n```ml\nfn simulate[T, E](body: fn() -> T does (Async, E)) -> T does E\n```" };
    /// `EFF-47`
    pub const EFF_47: Self = Self { id: "EFF-47", text: "**One task at a time:** Code that waits lets other tasks run, so two tasks that read something, wait, and then write it can undo each other's work. A `Lock` lets only one task at a time run a piece of code:\n```ml\nfn lock() -> Lock does Async\nfn alone[T, E](lock: Lock, body: fn() -> T does (Async, E)) -> T does (Async, E)\n```\n```ml\nlet saving = async.lock()\n// ...\nasync.alone(saving, fn() {\n  let notes = load()          // waits for the file\n  save(notes.push(note))      // no other task is between the two\n})\n```\n- `alone` waits until no other task runs code under the same lock, runs `body`, and gives its result. Tasks get their turn in the order in which they came.\n- The lock is free again however `body` ends: with a result, a failure, a panic that a scope passes on, or by being cancelled. A task that is cancelled while it waits for its turn does not get it.\n- Calling `alone` with a lock inside of `body` of the same lock would wait forever, and is a panic that says so.\n- A `Lock` is an ordinary value: it can be kept, and used by tasks. It works under `async.simulate` in the same way." };
    /// `MODE-01`
    pub const MODE_01: Self = Self { id: "MODE-01", text: "**The two modes:** A value is either ordinary or `local`. A mode does not change what a value is; it only restricts what may be done with it." };
    /// `MODE-02`
    pub const MODE_02: Self = Self { id: "MODE-02", text: "Without an annotation, a value is ordinary. Functions passed as arguments are the exception: they are `local` (`[MODE-41]`)." };
    /// `MODE-03`
    pub const MODE_03: Self = Self { id: "MODE-03", text: "Modes are checked when the program is compiled. They cost nothing at run time." };
    /// `MODE-36`
    pub const MODE_36: Self = Self { id: "MODE-36", text: "**Where modes are written:** `local` is written only on parameters, such as `tx: local Tx` or `local self`. The variables and closures that hold a `local` value need no annotation." };
    /// `MODE-04`
    pub const MODE_04: Self = Self { id: "MODE-04", text: "A `local` value SHALL NOT be used after the block it belongs to has ended. For a parameter, that is the body of the function." };
    /// `MODE-05`
    pub const MODE_05: Self = Self { id: "MODE-05", text: "A `local` value MAY be used, put into a variable of the same block or one inside it, and passed to a parameter that is `local`. It SHALL NOT be:\n- returned, raised as an error, or given to `resume`\n- put into a record, variant, tuple, list, or any other value\n- used where an ordinary value is expected, such as for a parameter of type `T`\n\nComparing a `local` value, putting it into a text with `${...}`, and calculating with a `local` number only read it: `count + 1` and `\"${count}\"` are fine for `count: local i32`. Arithmetic of another type is a call of a function that could give the value back, so `a + b` is an error for a `local` value of such a type.\n\nA value of a number type (`i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`, `usize`, `f32`, or `f64`), `Bool`, `Char`, or `Unit` is copied when it is passed or stored, so `local` says nothing about it: a `local` value of such a type can be passed, returned, stored, and captured like any other, and writing `local` on a parameter of such a type has no meaning. No other type is like this: a type parameter does not count, a `String` does not count, a record or variant does not count even if all of its fields have such types, and an `opaque` type such as `Duration` does not count, because its content is not the caller's business. A type alias counts as the type that it stands for, so an alias of one of these types is copied in the same way.\nA `for` loop MAY go through a `local` value when the type of the items is one of the collections that the library gives `Iter`: `Array`, `List`, `Map`, `Set`, or `Range`. In `for pat in items`, if `items` is `local` and its type is one of these, each variable that `pat` binds is `local` in the body, except for a variable of one of the copied types above. The body therefore cannot keep such an element, for example in a variable outside the loop, in a returned value, in a closure, or in another array or collection. An element that is itself a collection is `local` too, so a `for` loop over it follows the same rule for its elements. A `local` value of any other type that implements `Iter` SHALL NOT be the items of a `for`." };
    /// `MODE-06`
    pub const MODE_06: Self = Self { id: "MODE-06", text: "Because nothing contains a `local` value, anything read out of one is ordinary, and so is the result of every call. To protect what is inside, make the type `opaque` (`[MOD-14]`).\n```ml\n// fn transaction[T, E](body: fn(local Tx) -> T does E) -> T does Db, E\nlet order = transaction(fn(tx) tx.load(id))   // fine: the order is an ordinary value\nlet saved = transaction(fn(tx) tx)            // error: tx would outlive the transaction\nlet saved = transaction(fn(tx) Some(tx))      // error: an Option cannot hold it either\n```" };
    /// `MODE-41`
    pub const MODE_41: Self = Self { id: "MODE-41", text: "**Functions as arguments:** A parameter whose type is a function type is `local` without saying so. A function that keeps its argument writes `kept`:\n```ml\nfn map[A, B, E](items: List[A], change: fn(A) -> B does E) -> List[B] does E\nfn button(text: String, on_click: kept fn() -> Unit) -> Button\n```\n- This holds for the parameters of functions, effect operations, trait functions, and function types. An alias of a function type counts as a function type.\n- Function types elsewhere, such as in a field, a result, or `List[fn() -> Unit]`, are ordinary.\n- `kept` is written only before the function type of a parameter, and `local` never is." };
    /// `MODE-17`
    pub const MODE_17: Self = Self { id: "MODE-17", text: "The less restricted value fits where the more restricted one is expected:\n- An ordinary value MAY be passed where a `local` one is expected.\n- A function that does not keep its argument MAY be passed where one that keeps it is expected.\n- None of these works the other way around." };
    /// `MODE-20`
    pub const MODE_20: Self = Self { id: "MODE-20", text: "A closure that uses a `local` value from outside is itself `local`, for as long as that value. A closure that uses a `mut` variable from outside shares that variable rather than copying it, so it is also `local` to the variable's block. To keep the current value instead, copy it first: `let now = total`." };
    /// `MODE-30`
    pub const MODE_30: Self = Self { id: "MODE-30", text: "Closures SHALL NOT refer to themselves or to each other in a circle. Top-level functions can." };
    /// `MODE-25`
    pub const MODE_25: Self = Self { id: "MODE-25", text: "**Scoped helpers:** A library that offers something that needs cleanup, such as a database transaction, SHOULD offer a function that passes it as a `local` value, so it cannot be kept, and releases it with `defer` (`[EXP-32]`):\n```ml\nfn transaction[T, E](body: fn(local Tx) -> T does E) -> T does Db, E {\n  let tx = Db.begin()\n  defer tx.rollback_if_open()\n  let result = body(tx)\n  tx.commit()\n  result\n}\n```" };
    /// `MODE-26`
    pub const MODE_26: Self = Self { id: "MODE-26", text: "**`panic`:** A `panic` signals a bug and cannot be caught. It ends the whole program, per `[PRG-05]`. Only a test can expect one, with `assert_panics` (`[MOD-30]`); no program can. Pending `defer` expressions are NOT guaranteed to run. When code outside of the standard library calls `panic(message)`, the message of the panic is followed by a line with the path of the file in its package and the line of the call. The same line follows the message of a panic that the program itself causes, with the place of the expression: an index that is not in the array, a division or a remainder by zero, and a result of a calculation that does not fit its type. And a function of the standard library that stops the program on behalf of its caller, such as `expect` of `Option` and `Result`, `slice`, `split`, `split_once`, and `replace` of text, and `between` and `text` of `std/random`, gives the line of the call in the code of the program. Code of the standard library gives no place, because its lines say nothing to the person who wrote the program." };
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
    pub const EXP_05: Self = Self { id: "EXP-05", text: "`let mut ident = expr` introduces a locally mutable binding; `mut` is restricted to local bindings and parameters and SHALL NOT appear on module-level bindings." };
    /// `EXP-06`
    pub const EXP_06: Self = Self { id: "EXP-06", text: "Shadowing an existing local binding in the same or inner scope with a new `let` is permitted." };
    /// `EXP-07`
    pub const EXP_07: Self = Self { id: "EXP-07", text: "Assignment has type `Unit` and requires its leftmost variable to be declared `mut`. `[GRM-10]` defines where it may appear.\n- `x = v` replaces the value of `x`.\n- `x.f = v` means `x = { x with f: v }`, and `x[i] = v` replaces `x` with an array that has `v` at index `i`. Other holders of the old value SHALL NOT see the change. The compiler MAY change the value in place if nobody can tell the difference." };
    /// `EXP-08`
    pub const EXP_08: Self = Self { id: "EXP-08", text: "Function parameters MAY be called positionally or by label (`transfer(from: a, to: b, amount: 100)`); once a labeled argument is used in a call, all subsequent arguments in that call SHALL be labeled. Every parameter SHALL be given exactly once. There are no default values, and a function name cannot be overloaded. Renaming a parameter of a `pub` function is a breaking change." };
    /// `EXP-09`
    pub const EXP_09: Self = Self { id: "EXP-09", text: "Shorthand punning is permitted when the variable name matches the parameter label (`transfer(from:, to:, amount:)`)." };
    /// `EXP-10`
    pub const EXP_10: Self = Self { id: "EXP-10", text: "The pipeline operator `lhs |> f(args...)` desugars to passing `lhs` as the first unlabeled argument of `f` (`f(lhs, args...)`)." };
    /// `EXP-11`
    pub const EXP_11: Self = Self { id: "EXP-11", text: "A placeholder `_` MAY be used in a pipeline stage to position `lhs` in a non-first or labeled argument slot (`x |> clamp(_, min: 0, max: 10)`)." };
    /// `EXP-50`
    pub const EXP_50: Self = Self { id: "EXP-50", text: "**A block after a call:** `f(a, b) { body }` means `f(a, b, fn() { body })`. The block is a closure without parameters (`[EXP-26]`), and it is the last argument. When it is the only argument, the parentheses are left out: `f { body }`.\n```ml\nasync.alone(lock) {\n  let count = load()\n  save(count + 1)\n}\ndiv {\n  class(\"add-form\")\n  h2 { text(\"New note\") }\n}\n```\n- Without parentheses, the function SHALL be named by a lower-case name, alone or after `.`: `div`, `html.div`, `Ui.section`, and the method call `lock.alone` (`[EXP-39]`). `Name { ... }` with an upper-case name creates a record. `f() { body }` is a compile-time error, because `f { body }` says the same.\n- The `{` SHALL be on the same line as the end of the call. A `{` at the start of a line begins a new statement (`[GRM-02]`).\n- Between `if`, `while`, `match`, `handle`, or `in` and their `{`, a block never follows a call (`[GRM-13]`): `if ready(x) { a }` runs `a` when `ready(x)` is true.\n- The block is an argument without a name, so it SHALL NOT follow an argument with a name (`[EXP-08]`).\n- The block follows every rule of a closure: what it may use from outside (`[MODE-20]`), `local` and `kept` (`[MODE-41]`), and its effects, which the type of the function's parameter allows and passes on to the caller. Its value is its last expression. `return`, `break`, and `continue` SHALL NOT leave it, because they would look as if they left the function or loop around the call (`[EXP-22]`). `?` and `Fail` leave it as from any closure." };
    /// `EXP-12`
    pub const EXP_12: Self = Self { id: "EXP-12", text: "`match scrutinee { pat1 => expr1, pat2 => expr2 }` evaluates arms top-to-bottom and executes the first matching arm." };
    /// `EXP-13`
    pub const EXP_13: Self = Self { id: "EXP-13", text: "Supported patterns:\n- Literals (`0`, `\"ok\"`, `true`, `'a'`), wildcards (`_`), and variable bindings (`x`).\n- Tuples `(p1, p2)` and records `{ field1: p1, field2, .. }` (`..` ignores remaining fields).\n- ADT variants (`Some(x)`, `Err(NotFound)`).\n- Lists and arrays (`[]`, `[a, b]`, `[first, ..]`, `[first, ..rest]`), per `[EXP-49]`.\n- Or-patterns (`Pending | Retrying => ...`); every alternative in an or-pattern SHALL bind the exact same set of variable names with identical types and modes.\n- As-patterns (`x @ Some(_)`), binding the whole matched value alongside inner destructuring." };
    /// `EXP-49`
    pub const EXP_49: Self = Self { id: "EXP-49", text: "**Lists and arrays:** `[a, b]` creates a `List` where one is expected, and otherwise an `Array`. `[a, ..rest]` creates a `List` that starts with `a` and continues with the list `rest`.\n- In a pattern, `[a, b]` fits exactly two elements, and `[a, ..]` fits one or more. `[a, ..rest]` fits a `List` with one or more, and `rest` is the list without the first one.\n- `..rest` SHALL NOT be used with an `Array`, because it would copy all elements." };
    /// `EXP-14`
    pub const EXP_14: Self = Self { id: "EXP-14", text: "Arms MAY carry boolean guards (`pat if cond => expr`). Guards SHALL be pure." };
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
    pub const EXP_19: Self = Self { id: "EXP-19", text: "`for pat in items { body }` iterates over any type implementing the `Iter` trait `[TYP-34]`; `body` has type `Unit`. `a..b` and `a..=b` create a `Range` of integers, without and with the upper end; if the start is greater than the end, the range is empty." };
    /// `EXP-20`
    pub const EXP_20: Self = Self { id: "EXP-20", text: "`while cond { body }` and `while let pat = expr { body }` repeat while the condition or pattern holds; `body` has type `Unit`." };
    /// `EXP-21`
    pub const EXP_21: Self = Self { id: "EXP-21", text: "`break` exits the innermost enclosing loop; `continue` advances to the next iteration; both have type `Never` and run pending `defer` expressions per `[EXP-33]`." };
    /// `EXP-22`
    pub const EXP_22: Self = Self { id: "EXP-22", text: "`return expr` exits the enclosing function or closure immediately (type `Never`) and runs pending `defer` expressions per `[EXP-33]`. `return expr` can leave a `handle` body, but `return`, `break`, and `continue` SHALL NOT leave a handler clause. `break` and `continue` SHALL NOT leave a closure." };
    /// `EXP-23`
    pub const EXP_23: Self = Self { id: "EXP-23", text: "`{ base with f1: v1, f2: v2 }` constructs a new record of the same type as `base`, overriding only the specified fields; all specified fields SHALL exist on the record type and match their declared types. As in a record creation, a field without a value takes the variable of its name: `{ base with total }` means `{ base with total: total }`." };
    /// `EXP-25`
    pub const EXP_25: Self = Self { id: "EXP-25", text: "Tuple elements are accessed by zero-based index (`pair.0`, `pair.1`)." };
    /// `EXP-26`
    pub const EXP_26: Self = Self { id: "EXP-26", text: "A closure is written with `fn`, as the type of a function is: `fn(x, y) x + y`, `fn() 0`, or `fn(x: i32) -> i32 { ... }`. Its body is one expression or a block. With a result type, it is a block. A declaration has a name after `fn`, and a closure has `(`." };
    /// `EXP-27`
    pub const EXP_27: Self = Self { id: "EXP-27", text: "Closure parameter types, return types, effect rows, and modes are inferred from context and captured bindings per `[MODE-20]`." };
    /// `EXP-28`
    pub const EXP_28: Self = Self { id: "EXP-28", text: "Plain interpolated strings (`\"Hello, ${name}!\"`) require each interpolated expression to implement `Display`, and evaluate to `String`. `value.display()` gives the same text as `\"${value}\"`. There is no third way, such as `to_string()`, and the message for a call of `to_string` that does not exist names these two." };
    /// `EXP-29`
    pub const EXP_29: Self = Self { id: "EXP-29", text: "A tagged template calls the function named by its tag with two arguments: an `Array[String]` of the static fragments and an `Array[V]` of the interpolated values, where the function's second parameter determines `V`. If the module that defines `V` has a function `embed`, each value is passed through `V.embed` first, so values of different types can be mixed. There is always one more fragment than there are values. The two SHALL NOT be joined before the call.\n```ml\nsql\"select * from users where id = ${id}\"\n// calls sql([\"select * from users where id = \", \"\"], [SqlValue.embed(id)])\n\n// in the module that defines SqlValue\npub fn embed[T: ToSql](value: T) -> SqlValue { value.to_sql() }\n```" };
    /// `EXP-30`
    pub const EXP_30: Self = Self { id: "EXP-30", text: "**Self-Tail-Calls:** Direct self-recursive calls in tail position SHALL execute in constant stack space." };
    /// `EXP-48`
    pub const EXP_48: Self = Self { id: "EXP-48", text: "Running out of stack or memory is a `panic`, never undefined behavior." };
    /// `EXP-32`
    pub const EXP_32: Self = Self { id: "EXP-32", text: "`defer expr` is a statement that schedules `expr`, of type `Unit`, to run when the enclosing block ends. It takes effect only once execution reaches it.\n```ml\nlet tx = Db.begin()\ndefer tx.rollback_if_open()\nlet user = find_user(id)   // if this fails, the rollback still runs\ntx.commit()\n```" };
    /// `EXP-33`
    pub const EXP_33: Self = Self { id: "EXP-33", text: "Deferred expressions SHALL run however the block ends: normally, through `return`, `break`, `continue`, or `?`, or because a handler stopped it per `[EFF-13]`. `panic` is the only exception, per `[MODE-26]`." };
    /// `EXP-34`
    pub const EXP_34: Self = Self { id: "EXP-34", text: "Deferred expressions in a block run in reverse order, last declared first, after the block's result has been computed. In a loop body they run at the end of each iteration." };
    /// `EXP-35`
    pub const EXP_35: Self = Self { id: "EXP-35", text: "A deferred expression runs with the same effect handlers in scope as its block, and its effects count toward the enclosing function's effect row." };
    /// `EXP-36`
    pub const EXP_36: Self = Self { id: "EXP-36", text: "A deferred expression SHALL NOT fail outward:\n- An operation returning `Never` (e.g., `Fail.raise`) SHALL be handled inside the deferred expression; otherwise it is a compile-time error. The same holds for calling a function with such an effect, or with a row variable that does not have the bound `NoFail` (`[EFF-45]`).\n- `return`, `break`, `continue`, and `?` SHALL NOT exit the deferred expression.\n- If a handler outside the deferred expression stops any other operation it performs, the program panics." };
    /// `EXP-38`
    pub const EXP_38: Self = Self { id: "EXP-38", text: "A call made while its function has pending deferred expressions is not a tail call, so `[EXP-30]` does not apply to it." };
    /// `EXP-39`
    pub const EXP_39: Self = Self { id: "EXP-39", text: "`value.name(args)` calls the function `name` from the module that defines the type of `value`, passing `value` as the first argument. If that module has no visible function `name`, it calls the trait method `name` implemented for the type. If several traits offer one, the call is a compile-time error; write `Trait.name(value, args)` instead. `tx.commit()` and `Tx.commit(tx)` are therefore the same call.\n- The type of `value` SHALL be known at that point; otherwise the compiler asks for an annotation.\n- The module does not need to be imported." };
    /// `EXP-40`
    pub const EXP_40: Self = Self { id: "EXP-40", text: "`Type.name(args)` calls the function `name` from the module that defines `Type`. If that module has no visible function `name`, it calls the one of a trait that `Type` implements, as in `[EXP-39]`. `Effect.name(args)` performs an effect operation; if the effect has no operation `name`, it calls the function `name` from the module that defines the effect." };
    /// `EXP-41`
    pub const EXP_41: Self = Self { id: "EXP-41", text: "To call a function stored in a record field, put the field access in parentheses: `(button.on_click)(event)`." };
    /// `EXP-42`
    pub const EXP_42: Self = Self { id: "EXP-42", text: "`items[i]` reads the element at index `i` of an `Array`, where `i: usize`. An index out of range is a `panic`. `items.get(i)` returns an `Option` instead." };
    /// `FFI-01`
    pub const FFI_01: Self = Self { id: "FFI-01", text: "Foreign functions are declared inside target-tagged `extern` blocks:\n```ml\nextern \"c\" {\n  fn sqlite3_open(path: CStr, db: Ptr[Ptr[SqliteDb]]) -> i32 does IO\n}\n\nextern \"js\" from \"date-fns\" {\n  fn format(date: JsValue, fmt: String) -> String does ()\n}\n```\nThe text after `from` names a JavaScript module. If it starts with `./`, it is a file in the folder of the Asterion module, or further inside.\n\nA function in an `extern` block MAY have `pub` or `pub(pkg)` before `fn`, with the meaning that it has on any function (`[MOD-11]`); without one, it is visible only in its module. A visibility does not change what a package with `extern` declarations needs: `[PKG-11]` and `[PKG-12]` count the declarations of the package, whether they are visible to other packages or not, and a `pub` one is a public function of the package like any other (`[PKG-14]`)." };
    /// `FFI-02`
    pub const FFI_02: Self = Self { id: "FFI-02", text: "Every `extern` declaration SHALL specify explicit parameter types, return type, and effect row. Leaving out the row is a compile-time error." };
    /// `FFI-03`
    pub const FFI_03: Self = Self { id: "FFI-03", text: "The empty row `does ()` claims that a foreign function is pure (e.g., deterministic math or formatting). The compiler trusts this claim and cannot verify it." };
    /// `FFI-04`
    pub const FFI_04: Self = Self { id: "FFI-04", text: "An `extern` function is called like any other function, so calling one with effects requires those effects in the caller's row." };
    /// `FFI-22`
    pub const FFI_22: Self = Self { id: "FFI-22", text: "The effect row of an `extern` declaration MAY contain only `IO` (`[PRG-08]`), `Async` (`[FFI-12]`), and the effects of the functions that it passes to foreign code (`[FFI-27]`). Foreign code cannot perform an application's own effects; a handler function connects the two, per `[PRG-09]`." };
    /// `FFI-23`
    pub const FFI_23: Self = Self { id: "FFI-23", text: "**Checking values from JS:** Every value that comes from JS, as a result or as an argument to an Asterion function that JS calls, SHALL be checked against its declared type at run time, including the contents of records and arrays. For example, `3.7` is not an `i32`. Strings with broken surrogate pairs are rejected. A mismatch is a panic. If the type is a type parameter, there is nothing to check: the foreign code promises to pass on only values that it got for this type. So a type parameter in what comes from JS SHALL also be in what is passed to JS: in a part of a parameter that is not a function, or in the result of a function that JS can call with values that it has. `fn make[T]() -> T` is an error, and so is `fn repeat[T](f: fn(T) -> T) -> T`, because JS has no `T` to call `f` with. In JS, a value has the form that the program gives it, in both directions: a tuple is an array of that length, a record is an object, and a value of a type with variants is an object whose field `tag` holds the name of the variant, next to its fields, which are named `_0`, `_1`, and so on if the variant does not name them, as in `{ tag: \"Rgb\", _0: 1, _1: 2 }`. `Option` is different: `None` is `null` or `undefined` when it comes from JS and `null` when it goes there, and `Some(x)` is `x`. So `Option[Unit]` and an `Option` directly inside of an `Option` are errors, because JS could not tell `None` from `Some(())` or `Some(None)`. If a type parameter stands for `Unit`, passing `Some(())` to JS as `Option[T]` is a panic. A function that comes from JS can have only `IO` in its row, so it cannot wait as an `extern` function can (`[FFI-12]`): what the program calls it with is passed to JS in the same way, and its result is checked. A function that goes to JS, also inside of a record, an array, or a variant, checks what JS calls it with. A type MAY contain itself, as a tree does, and a value of any depth is checked without running out of stack." };
    /// `FFI-27`
    pub const FFI_27: Self = Self { id: "FFI-27", text: "**Effects of callbacks:** A function that goes to JS MAY have effects, except `Async`. Foreign code can call it while the `extern` function that got it runs, so its effects SHALL also be in the row of that `extern` function, and calling that function needs them (`[FFI-04]`):\n```ml\nextern \"js\" from \"./page.js\" {\n  fn on_click(run: kept fn() -> Unit does Console) -> Unit does IO, Console\n}\n```\nWhen foreign code calls the function, also one that such a function returned, it uses the handlers around the call of the `extern` function that got it (`[EFF-30]`):\n- The real handlers of system effects (`[PRG-06]`) and the handler of `main` for `Fail` come from the runtime, not from a `handle`. They stay while foreign code can call the program, also after the call and after `main` ended. A `Fail` that reaches the handler of `main` in a later call ends the program as at the end of `main` (`[PRG-05]`): the error is written to standard error, and the exit code is 1.\n- A `handle` or `try` of the program answers only while the call of the `extern` function runs. An operation for it in a later call is a panic.\n- When a handler around the call stops the code, as a `try` does with a failure, this passes through the foreign code as a JavaScript `throw` does, and pending `defer` expressions run. Foreign code that catches it and goes on is a panic.\n- A function that waits cannot go to JS: foreign code would get it back before it is done, and it would go on outside of every `async.scope` (`[EFF-22]`). An operation of a real handler that waits, such as one of `Http`, is a panic in a function that foreign code calls.\n- A type parameter for effects in the row of an `extern` declaration is not supported yet." };
    /// `FFI-12`
    pub const FFI_12: Self = Self { id: "FFI-12", text: "**Foreign functions that wait:** An `extern \"js\"` function whose row has `Async` returns a JavaScript promise. Calling it waits until the promise is settled, and other tasks run meanwhile (`[EFF-21]`). So a page can wake a task when someone clicks:\n```ml\nextern \"js\" from \"./page.js\" {\n  fn next_click() -> i32 does IO, Async\n}\n```\n```js\nexport const next_click = () =>\n  new Promise((resolve) => document.addEventListener(\"click\", (event) => resolve(event.button), { once: true }));\n```\n- The value that the promise is resolved with is the result, and it is checked as any result of foreign code (`[FFI-23]`). A value that is not a promise counts as a promise that is already resolved with it, as for `await` in JavaScript.\n- A rejected promise is an exception of foreign code, as if the foreign function had thrown what the promise is rejected with: the program cannot catch it, its pending `defer` expressions run, and it ends as JavaScript ends with an exception that nobody catches.\n- A task that is cancelled while it waits for the promise, by `async.timeout` or by a failing task of its scope, stops waiting at once and runs its pending `defer` expressions (`[EFF-36]`). What the promise is settled with later is dropped. Foreign code is not told.\n- Once the foreign function has returned its promise, foreign code that calls a function of the program calls it after the call, also while the promise is not settled: a `handle` or `try` of the program around the call does not answer it (`[FFI-27]`).\n- A promise that is never settled holds the call forever. If nothing else is left that could wake the program, it ends with a panic that names the function (`[PRG-05]`), and does not look like a success.\n- Under `async.simulate`, calling such a function is a panic, because the simulation cannot know when the promise is settled, and two runs would not do the same (`[EFF-24]`)." };
    /// `ARC-02`
    pub const ARC_02: Self = Self { id: "ARC-02", text: "**All errors at once:** The compiler SHALL continue after an error and report all independent errors. Code that could not be understood is marked, so that it does not cause further messages.\n- Such a mark can only be made together with a reported error, so a program that contains one never runs." };
    /// `ARC-28`
    pub const ARC_28: Self = Self { id: "ARC-28", text: "**Order of checks:** If a function has type or effect errors, its modes are not checked, to avoid misleading messages. Errors in one function SHALL NOT prevent checking of others." };
    /// `ARC-04`
    pub const ARC_04: Self = Self { id: "ARC-04", text: "Every message names the rule behind it, such as `[MOD-05]`, where there is one." };
    /// `ARC-22`
    pub const ARC_22: Self = Self { id: "ARC-22", text: "**Messages:** Every message SHALL say what is wrong in plain words, point to the place, and suggest a fix where one is known. `asterion explain MOD-05` prints the rule behind it." };
    /// `ARC-21`
    pub const ARC_21: Self = Self { id: "ARC-21", text: "**Errors and warnings:** Anything this specification forbids is an error. Warnings are for code that is valid but probably wrong, such as unreachable match arms, and unused variables and imports. `--deny-warnings` turns them into errors. There is no way to turn a warning off globally; a single one is silenced where it occurs, by rewriting the code (for example `let _ = x`). A variable that the code only gives values to with `=` is unused too. The parameters of a function at the top level of a module are variables as well, unless the program uses the function as a value, because its type asks for them there; those of functions in traits, implementations, and `extern` blocks are not warned about. A name that starts with `_` is never warned about." };
    /// `ARC-05`
    pub const ARC_05: Self = Self { id: "ARC-05", text: "The syntax tree SHALL contain the whole text of a file, including spaces and comments." };
    /// `ARC-06`
    pub const ARC_06: Self = Self { id: "ARC-06", text: "Parsing a file SHALL NOT depend on any other file." };
    /// `ARC-20`
    pub const ARC_20: Self = Self { id: "ARC-20", text: "**Limits:** The compiler SHALL NOT crash or run forever, whatever the program looks like. Nesting, the size of types, and checking of patterns have fixed limits, which are the same on every machine. Reaching one is reported as an error. Lowering one is a breaking change." };
    /// `ARC-25`
    pub const ARC_25: Self = Self { id: "ARC-25", text: "**Reproducible builds:** The same source, lock file, and compiler version SHALL give byte-for-byte the same output, on every machine and in every directory. The output contains no time, no name of a machine or a user, and no path outside of the program." };
    /// `ARC-24`
    pub const ARC_24: Self = Self { id: "ARC-24", text: "**Formatting:** `asterion fmt` has one style and no options. Formatting SHALL NOT change the meaning of a program or lose comments, and formatting twice gives the same result as once. A function signature is written on one line if it fits. If it does not and it has parameters, each parameter goes on its own line, and the result and the effects follow the closing bracket: `) -> Option[T] does E {`. If that line is too long, or there are no parameters, `does` and the effects go on a line of their own, indented, and effects that do not fit there fill the lines after it." };
    /// `ARC-18`
    pub const ARC_18: Self = Self { id: "ARC-18", text: "**Targets:** A target is what a program is turned into: JavaScript or machine code. The same program SHALL give the same results on every target." };
    /// `GRM-01`
    pub const GRM_01: Self = Self { id: "GRM-01", text: "Statements end at a newline or `;`. A newline does **not** end a statement when any of these holds:\n- The innermost brackets around it are `( )`, `[ ]`, or the `{ }` of a record or record update.\n- The line is unfinished: its last token cannot end an expression, such as an operator, `,`, `=`, `=>`, `->`, or an opening bracket.\n- The next line starts with `|>`, `->`, `.`, `+`, `*`, `/`, `%`, `&&`, `||`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `..`, `..=`, `else`, `with`, `does`, or `deriving`." };
    /// `GRM-02`
    pub const GRM_02: Self = Self { id: "GRM-02", text: "A line starting with `-`, `(`, `[`, `{`, or `?` begins a new statement, because each of these can start an expression. To split a long expression at `-`, put the operator at the end of the line." };
    /// `GRM-03`
    pub const GRM_03: Self = Self { id: "GRM-03", text: "A line starting with `|` continues the previous line inside a sum type declaration or a pattern." };
    /// `GRM-04`
    pub const GRM_04: Self = Self { id: "GRM-04", text: "Match arms, handler clauses, and the signatures inside `effect`, `trait`, and `extern` are separated by a newline, `,`, or `;`. Record fields and arguments are separated by `,`." };
    /// `GRM-05`
    pub const GRM_05: Self = Self { id: "GRM-05", text: "The variants of a sum type have `|` between them: `type Caller = Anyone | Customer(String)`. A `|` MAY also be before the first one, and it SHALL be there if the type has only one variant. `type A = B` is therefore always an alias, and `type A = | B` is always a sum type with one variant. `type A = B(i32)` is an error, because a name followed by `(` cannot be an alias, and the message says that the `|` is missing. If the `B` of `type A = B` is not a name that exists, the message says the same, as the writer may have meant a variant. The formatter writes the first `|` when each variant is on its own line, and leaves it out when all are on one line." };
    /// `GRM-06`
    pub const GRM_06: Self = Self { id: "GRM-06", text: "`as`, `from`, and `pkg` have special meaning only in the positions shown and are otherwise ordinary identifiers." };
    /// `GRM-07`
    pub const GRM_07: Self = Self { id: "GRM-07", text: "An effect row belongs to the nearest function type on its left: in `fn(A) -> fn(B) -> C does E`, the inner function has the effects. Parentheses change this: `fn(A) -> (fn(B) -> C) does E`." };
    /// `GRM-22`
    pub const GRM_22: Self = Self { id: "GRM-22", text: "**Several effects in a type:** In a function type, several effects are written in parentheses, because a list there would run into the commas around it: `body: fn() -> T does (Db, E)`. A row passed as a type argument (`[EFF-38]`) is written the same way: `Job[Net]`, `Job[(Net, Clock)]`. A row without effects is `()`. After `does` in a declaration, the list ends at the body, so it needs no parentheses." };
    /// `GRM-09`
    pub const GRM_09: Self = Self { id: "GRM-09", text: "Primitive type names (`i32`, `f64`, ...) are lowercase by exception to `[LEX-08]` and SHALL NOT be redefined." };
    /// `GRM-10`
    pub const GRM_10: Self = Self { id: "GRM-10", text: "An assignment may appear only as a statement, the body of a match arm or handler clause, or the body of a closure. It SHALL NOT appear inside a larger expression." };
    /// `GRM-11`
    pub const GRM_11: Self = Self { id: "GRM-11", text: "**Precedence**, from loosest to tightest: `|>`, `||`, `&&`, comparisons, ranges, `+ -`, `* / %`, unary `-`, `!`, and `try`, then `.`, calls, indexing, and `?`. So `try parse(text) == Ok(email)` compares the result of `try`. Binary operators group to the left. Comparisons and ranges do not chain: `a < b < c` is a compile-time error." };
    /// `GRM-12`
    pub const GRM_12: Self = Self { id: "GRM-12", text: "A closure, `return`, and everything after them extend as far right as possible. To use a closure as an operand, put it in parentheses." };
    /// `GRM-13`
    pub const GRM_13: Self = Self { id: "GRM-13", text: "**Headers:** The expression between `if`, `match`, `handle`, `in`, or `while` and its `{` SHALL NOT contain a record creation (`Order { ... }`) or a block after a call (`[EXP-50]`) unless it is inside parentheses or brackets. The first `{` after the expression therefore always belongs to the `if`, `match`, `handle`, `for`, or `while`." };
    /// `GRM-23`
    pub const GRM_23: Self = Self { id: "GRM-23", text: "**A block after a call** (`call`, `[EXP-50]`) starts on the line where the call ends, and only one block follows a call. A block without `arguments` follows only a `lower` name, alone or after `.`. After an `Upper` name, `{` starts a record creation instead. A `stage` of a pipeline has no block." };
    /// `GRM-14`
    pub const GRM_14: Self = Self { id: "GRM-14", text: "In an expression, `[ ]` after a value always means indexing. Type arguments are not written in expressions; annotate the binding instead: `let queue: Queue[i32] = Queue.new()`." };
    /// `GRM-15`
    pub const GRM_15: Self = Self { id: "GRM-15", text: "`?` after an expression is the postfix operator `[EFF-18]`. Where an expression is expected, it starts a typed hole `[LEX-10]`." };
    /// `GRM-16`
    pub const GRM_16: Self = Self { id: "GRM-16", text: "In a pipeline, a trailing `?` applies to the result of the stage: `x |> parse()?` means `parse(x)?`. `_` may appear only as a direct argument of a stage (`[EXP-11]`)." };
    /// `GRM-17`
    pub const GRM_17: Self = Self { id: "GRM-17", text: "The range check for a number literal includes a `-` directly before it, so `-2147483648` is a valid `i32`. Precedence is not affected: `-2.abs()` means `-(2.abs())`." };
    /// `GRM-18`
    pub const GRM_18: Self = Self { id: "GRM-18", text: "`(e)` is grouping, `()` is the `Unit` value, and `(a, b)` is a tuple. `[a, b]` creates a `List` or an `Array` (`[EXP-49]`). `..` may appear once there, before the last item." };
    /// `GRM-19`
    pub const GRM_19: Self = Self { id: "GRM-19", text: "`..` may appear once in a record pattern or between `[ ]`, as the last item. The type name is optional when the type is already known: `{ id, .. }` and `Order { id, .. }` are both allowed." };
    /// `GRM-21`
    pub const GRM_21: Self = Self { id: "GRM-21", text: "Text that does not follow this grammar is a compile-time error. The compiler still reads the rest of the file and reports further errors (`[ARC-02]`)." };
    /// `PRG-01`
    pub const PRG_01: Self = Self { id: "PRG-01", text: "A program starts at the function `main` in the module `main` (`src/main.ast`). A package without that module is a library.\n```ml\nimport std/console with Console\n\nfn main() -> Unit does Console {\n  Console.print_line(\"Hello!\")\n}\n```" };
    /// `PRG-02`
    pub const PRG_02: Self = Self { id: "PRG-02", text: "`main` SHALL have no parameters and no type parameters, and SHALL return `Unit` or `ExitCode`. Command-line arguments are read with `Env.args()`." };
    /// `PRG-03`
    pub const PRG_03: Self = Self { id: "PRG-03", text: "The effect row of `main` MAY contain only system effects (`[PRG-06]`) and `Fail[X]`, where `X` implements `Display`. Every other effect SHALL be handled inside the program. The row of `main` therefore lists everything the program can do to the outside world." };
    /// `PRG-10`
    pub const PRG_10: Self = Self { id: "PRG-10", text: "Library code SHALL NOT assume which handlers `main` installs. Its signatures name the effects it needs, and nothing else is available to it." };
    /// `PRG-04`
    pub const PRG_04: Self = Self { id: "PRG-04", text: "Top-level `let` values SHALL be pure. They are evaluated before `main`, each one after the values it uses, regardless of their order in the file. Values that depend on themselves, directly or through other values and functions, are a compile-time error, even if such a function is not called." };
    /// `PRG-05`
    pub const PRG_05: Self = Self { id: "PRG-05", text: "The program ends when `main` ends:\n- If `main` returns `Unit`, the exit code is 0. If it returns an `ExitCode`, that code is used.\n- If a `Fail` reaches the end of `main`, the error is written to standard error and the exit code is 1.\n- If the program panics, the message is written to standard error and the exit code is 101.\n- If the program is about to end while `main`, or a task of it, still waits, because nothing is left that could wake it, such as a foreign function whose promise is never settled (`[FFI-12]`), that is a panic, not a success: the message says what was waited for if the runtime knows, as in ``the program ended while `main` waited for the foreign function `never` ``, and the exit code is 101. Node tells the runtime when this is the case, with its event `beforeExit`. A browser has no such moment, and the page just goes on waiting.\n- If the operating system asks the program to stop (Ctrl-C or `SIGTERM`), `main` is stopped and pending `defer` expressions run per `[EXP-33]`. A second request ends the program immediately.\n- There is no function that exits the program directly, because it would skip pending `defer` expressions." };
    /// `PRG-06`
    pub const PRG_06: Self = Self { id: "PRG-06", text: "System effects are the standard effects whose real implementation comes from the runtime:\n\n| Effect | Purpose |\n|---|---|\n| `Console` | Standard input and output |\n| `Clock` | Current time |\n| `Random` | Secure random numbers |\n| `Env` | Arguments and environment variables |\n| `Files` | File system |\n| `Net` | Network connections |\n| `Http` | Requests to web servers |\n| `HttpServer` | Answers requests for web servers |\n| `Async` | Waiting |\n| `IO` | Calls to foreign code |\n\nThey are imported from the standard library, e.g. `import std/net with Net`." };
    /// `PRG-07`
    pub const PRG_07: Self = Self { id: "PRG-07", text: "System effects other than `IO` are ordinary effects: any part of a program, such as a test, MAY handle them itself instead of using the real implementation. The program's own handler takes priority per `[EFF-30]`." };
    /// `PRG-08`
    pub const PRG_08: Self = Self { id: "PRG-08", text: "`IO` has no operations, so it cannot be handled. It marks code that reaches the outside world through `extern`, and it stays visible in every caller's row up to `main`." };
    /// `PRG-09`
    pub const PRG_09: Self = Self { id: "PRG-09", text: "An application effect such as `Db` or `Orders` is connected to the real world by a **handler function**: a function that takes a body using the effect and handles it, using system effects to do so. `main` combines handler functions.\n```ml\n// in an adapter module\npub fn with_postgres[T, E](url: String, body: fn() -> T does (Db, E))\n  -> T does Net, Fail[DbError], E {\n  let pool = Pool.open(url)     // can fail: no database, no program\n  defer pool.close()\n  handle body() {\n    Db.query(query) => resume(try pool.run(query))\n  }\n}\n\n// in main.ast\nfn main() -> Unit does Env, Net, Fail[StartupError], Fail[DbError] {\n  let config = load_config()\n  postgres.with_postgres(config.db_url, fn() {\n    server.run(config.port, orders.handle_request)\n  })\n}\n```\nA failing query is reported where it was made (`[EFF-44]`), so it does not end the program. A test calls the same code with a different handler function, for example one that keeps its data in memory." };
    /// `PRG-11`
    pub const PRG_11: Self = Self { id: "PRG-11", text: "**`Console`:**\n```ml\npub effect Console {\n  fn print(text: String) -> Unit\n  fn print_line(text: String) -> Unit\n  fn read_line() -> Option[String]\n  fn read_all() -> String\n}\n```\n- `print` writes the text to the standard output. `print_line` writes a line end after it. Where output can only be written in whole lines, as in a browser, the text of `print` is written with the next line end, or when the program ends.\n- `read_line` returns the next line of the standard input without its line end, which is `\\n` or `\\r\\n`. At the end of the input, it returns `None`. `read_all` returns the rest of the input.\n- Input that is not UTF-8 is read with U+FFFD in the place of each wrong part. Where there is no input, as in a browser, the input is empty.\n- The real `Console` handler waits for `read_line` and `read_all` only when `main` names both `Async` and `Console`; otherwise it reads without waiting." };
    /// `PRG-12`
    pub const PRG_12: Self = Self { id: "PRG-12", text: "**`Env`:**\n```ml\npub effect Env {\n  fn args() -> Array[String]\n  fn var(name: String) -> String does Fail[EnvError]\n}\n\npub type EnvError = | Missing(String)\n```\n- `args` returns the arguments of the program, without the name of the program itself.\n- `var` returns the value of an environment variable. If there is none with this name, it fails with `Missing(name)`. `EnvError` implements `Display`." };
    /// `PRG-13`
    pub const PRG_13: Self = Self { id: "PRG-13", text: "**`Files`:**\n```ml\npub effect Files {\n  fn open(path: String, mode: Mode) -> File does Fail[FileError]\n  fn read(file: local File, count: usize) -> Array[u8] does Fail[FileError]\n  fn read_line(file: local File) -> Option[String] does Fail[FileError]\n  fn write(file: local File, bytes: Array[u8]) -> Unit does Fail[FileError]\n  fn seek(file: local File, position: u64) -> Unit does Fail[FileError]\n  fn close(file: File) -> Unit\n  fn info(path: String) -> Info does Fail[FileError]\n  fn list(path: String) -> Array[String] does Fail[FileError]\n  fn create_folder(path: String) -> Unit does Fail[FileError]\n  fn rename(from: String, to: String) -> Unit does Fail[FileError]\n  fn remove(path: String) -> Unit does Fail[FileError]\n}\n\npub opaque type File = i32\npub type Mode = Read | Write | Append | CreateNew\npub type Info = { size: u64, changed: Time, is_folder: Bool }\npub type FileError = { path: String, problem: FileProblem }\npub type FileProblem = NotFound | NotAllowed | IsFolder | Exists | NotText | Other(String)\n```\n\n| Function | Type |\n|---|---|\n| `with_file[T, E]` | `fn(String, Mode, fn(local File) -> T does (Files, E)) -> T does (Files, Fail[FileError], E)` |\n| `read_text` | `fn(String) -> String does (Files, Fail[FileError])` |\n| `write_text` | `fn(local File, String) -> Unit does (Files, Fail[FileError])` |\n| `read_bytes` | `fn(String) -> Array[u8] does (Files, Fail[FileError])` |\n| `save_text` | `fn(String, String) -> Unit does (Files, Fail[FileError])` |\n| `save_bytes` | `fn(String, Array[u8]) -> Unit does (Files, Fail[FileError])` |\n| `file` | `fn(i32) -> File` |\n| `number` | `fn(local File) -> i32` |\n\n- **Paths** are text. `/` separates folders on every system. A path that does not start at the root starts at the folder that the program was started in.\n- **`open`:** `Read` needs a file that exists. `Write` creates the file, or empties it. `Append` creates the file if needed, and everything is written at its end. `CreateNew` creates the file, and fails with `Exists` if it is there. A file that was opened with `Read` cannot be written, and one that was opened with another mode cannot be read: both fail with `NotAllowed`. Opening a folder fails with `IsFolder`.\n- **`read`** returns the next bytes, at most `count`, and at least one unless the file has ended. At the end, it returns an empty array. **`read_line`** returns the next line without its line end, and `None` at the end. It fails with `NotText` if the line is not UTF-8. Both go on where the last one stopped.\n- **`write`** writes all bytes. **`seek`** sets the place of the next `read` or `write`, counted in bytes from the start of the file.\n- **`close`** ends the use of the file. Using a file after `close`, or closing it twice, is a panic. A program SHOULD close a file with `defer`, or use `with_file`, which passes the file as a `local` value and closes it however `body` ends (`[MODE-25]`):\n  ```ml\n  let file = Files.open(\"orders.csv\", Read)\n  defer Files.close(file)\n  while let Some(line) = Files.read_line(file) { add(line) }\n  ```\n- **`info`** describes a file or folder. **`list`** returns the names in a folder, without the path, in the order of `Ord` for `String`. **`create_folder`** also creates the folders above it that are missing, and does nothing if the folder exists. **`rename`** replaces a file that has the new name. **`remove`** deletes a file, or a folder that is empty.\n- **Errors:** `path` is the path that was passed, or the one that the file was opened with. `Other` holds the message of the system. `FileError` implements `Display`.\n- `with_file` takes a path, a mode, and the code that uses the file. `read_text` takes a path, returns the whole file, and fails with `NotText` if it is not UTF-8. `write_text` writes the text as UTF-8. `read_bytes` takes a path and returns the whole file. `file(number)` makes a `File` and `number(file)` returns its number, so that a test can handle `Files`.\n- `save_text(path, text)` and `save_bytes(path, bytes)` replace the whole file at `path`, or create it. They write a new file whose path is `path` with `.tmp` at its end, close it, and rename it to `path`, so that a crash or a failure leaves the whole old file or the whole new one, and never a part. If writing or renaming fails, they remove the new file and fail with the error of the operation that failed; its path is the one of the new file, except for renaming, whose error has `path`. A program SHOULD NOT save to the same path from two tasks at the same time, because both write the same new file. `save_text` writes the text as UTF-8." };
    /// `PRG-14`
    pub const PRG_14: Self = Self { id: "PRG-14", text: "**`Clock`:**\n```ml\npub effect Clock {\n  fn now() -> Time\n}\n\npub opaque type Time = i64\n```\nA `Time` is a moment: the milliseconds since the start of 1970 in UTC, which the function `unix_millis(time)` returns as an `i64`. `from_unix_millis(millis)` makes a `Time`, so that a test can handle `Clock`. `Time` implements `Eq`, `Ord`, `Debug`, `Display`, `Encode`, and `Decode`. The clock of the system can be set, so a later call of `now` can return an earlier time.\n\n```ml\npub type Weekday = Monday | Tuesday | Wednesday | Thursday | Friday | Saturday | Sunday\npub type TimeError = { text: String, problem: TimeProblem }\npub type TimeProblem = NotATime | OutOfRange\n```\n\n| Function | Type |\n|---|---|\n| `parse` | `fn(String) -> Time does Fail[TimeError]` |\n| `year`, `month`, `day`, `hour`, `minute`, `second` | `fn(Time) -> i32` |\n| `weekday` | `fn(Time) -> Weekday` |\n| `plus` | `fn(Time, Duration) -> Time` |\n| `since` | `fn(Time, Time) -> Duration` |\n\n- The `Display` text of a `Time` is ISO 8601 in UTC with milliseconds, such as `2026-12-18T19:31:52.004Z`. A year before 0 or after 9999 has a sign and at least six digits, such as `+010000-01-01T00:00:00.000Z`. The `Debug` text of a `Time` is the same text, as that of a `Decimal` is its digits, so that `Note { id: 5, at: 2026-12-18T19:31:52.004Z }` is readable. The JSON of a `Time` is this text (`[TYP-26]`).\n- `parse` reads the text of RFC 3339: the date, `T`, the time with seconds and optionally `.` and fractions of a second, and `Z` or an offset such as `+02:00` or `-05:30`. It also reads `t` and `z`, and a year as `Display` writes it. Digits after the milliseconds are dropped, and the second 60 of a leap second is the first second of the next minute. It fails with `NotATime` for other text, and with `OutOfRange` for a part that is too large, such as the month 13, the 30th of February, or the hour 24, or for a moment that a `Time` cannot hold. `TimeError` implements `Display`.\n- The parts are those of the date and the time in UTC: `month` from 1 to 12, `day` from 1 to 31, `hour` from 0 to 23, `minute` and `second` from 0 to 59, and `weekday`. The calendar is the Gregorian one, also for the years before it was used, and the year before 1 is 0. `Weekday` starts with `Monday`, as ISO 8601 does, and implements `Eq`, `Ord`, and `Debug`.\n- `plus(time, duration)` is the moment that is `duration` later, and `since(later, earlier)` is the `Duration` from `earlier` to `later`, which is zero if `earlier` is the later one. They are functions and not `+` and `-`, because both operands of an operator have the same type (`[TYP-23]`). A result that a `Time` or a `Duration` cannot hold is a panic, as for `i64` (`[TYP-43]`).\n- The `Display` text of a `Duration` is `0ms` for zero; below one second, it is the milliseconds with `ms` (`250ms`, `999ms`); from one second to below one minute, it is whole seconds with a decimal point and the milliseconds when they are not zero, with trailing zeros left out (`1.5s`, `2s`, `59.999s`); otherwise it is the largest unit of days, hours, and minutes and the next smaller unit when that is not zero, without milliseconds (`1m 30s`, `2h 5m`, `3d 4h`); and its `Debug` text is the same text.\n- Local time zones are not part of this rule: the parts and the text are always in UTC." };
    /// `PRG-15`
    pub const PRG_15: Self = Self { id: "PRG-15", text: "**`Random`:**\n```ml\npub effect Random {\n  fn bytes(count: usize) -> Array[u8]\n}\n```\n\n| Function | Type |\n|---|---|\n| `between` | `fn(i32, i32) -> i32 does Random` |\n| `float` | `fn() -> f64 does Random` |\n| `pick[T]` | `fn(Array[T]) -> Option[T] does Random` |\n| `text` | `fn(usize, String) -> String does Random` |\n\n- `bytes` returns bytes from the secure source of the system. Each byte has every value with the same chance.\n- `between(low, high)` returns a number from `low` to `high`, both included, each with the same chance. It panics if `low` is larger than `high`.\n- `float` returns a number that is at least 0 and less than 1.\n- `pick(items)` returns one of the elements, or `None` for an empty array.\n- `text(length, characters)` returns `length` characters, each one picked from `characters`. It panics if `characters` is empty." };
    /// `PRG-16`
    pub const PRG_16: Self = Self { id: "PRG-16", text: "**`Http`:**\n```ml\npub effect Http {\n  fn open(request: Request) -> Stream does Fail[HttpError]\n  fn read(stream: local Stream, count: usize) -> Array[u8] does Fail[HttpError]\n  fn close(stream: Stream) -> Unit\n}\n\npub type Method = Get | Head | Post | Put | Patch | Delete | Options\npub type Header = { name: String, value: String }\npub type Request = { method: Method, url: String, headers: Array[Header], body: Array[u8] }\npub type Response = { status: u16, headers: Array[Header], body: Array[u8] }\npub opaque type Stream = { number: i32, status: u16, headers: Array[Header] }\n\npub type HttpError = { url: String, problem: HttpProblem }\npub type HttpProblem =\n  | BadUrl | Refused(String) | NameNotFound(String) | TimedOut(String) | Closed(String)\n  | NoAnswer(String) | NotText | InUse | NotAllowed\n\npub trait HasHeaders {\n  fn header_list(self) -> Array[Header]\n  fn with_header_list(self, headers: Array[Header]) -> Self\n}\n```\n\n| Function | Type |\n|---|---|\n| `request` | `fn(Method, String) -> Request` |\n| `with_header[T: HasHeaders]` | `fn(T, String, String) -> T` |\n| `add_header[T: HasHeaders]` | `fn(T, String, String) -> T` |\n| `with_body` | `fn(Request, Array[u8]) -> Request` |\n| `with_text` | `fn(Request, String) -> Request` |\n| `send` | `fn(Request) -> Response does (Http, Fail[HttpError])` |\n| `get` | `fn(String) -> Response does (Http, Fail[HttpError])` |\n| `post` | `fn(String, String) -> Response does (Http, Fail[HttpError])` |\n| `with_stream[T, E]` | `fn(Request, fn(local Stream) -> T does (Http, E)) -> T does (Http, Fail[HttpError], E)` |\n| `is_ok` | `fn(Response) -> Bool` |\n| `header[T: HasHeaders]` | `fn(T, String) -> Option[String]` |\n| `header_values[T: HasHeaders]` | `fn(T, String) -> Array[String]` |\n| `encode_query` | `fn(Array[(String, String)]) -> String` |\n| `encode_segment`, `decode_segment` | `fn(String) -> String` |\n| `text` | `fn(Response) -> String does Fail[HttpError]` |\n| `stream` | `fn(i32, u16, Array[Header]) -> Stream` |\n| `number`, `status`, `headers` | Of a `local Stream`: its number, its status, and its headers |\n\n```ml\nfn title(id: i32) -> String does Http, Fail[HttpError] {\n  let response = http.get(\"https://example.com/books/${id}\")\n  if response.is_ok() { response.text() } else { \"no title\" }\n}\n```\n- `open` sends the request and waits for the status and the headers of the answer. The body of the answer is then read in parts: `read` gives the next bytes, at most `count`, and at least one unless the body has ended; at the end, the array is empty. `close` ends the use of the stream, and stops the transfer if the body has not ended. Using a stream afterwards, or closing it twice, is a panic.\n- `send` is `open`, reading to the end, and `close`. `get(url)` and `post(url, text)` are `send` for the common cases; `post` sends the text as UTF-8. `with_stream` opens a stream, runs the code with it, and closes it however the code ends.\n- A status that says the server refused or failed, such as 404 or 500, is an answer and not a failure: `is_ok` says whether the status is from 200 to 299. `open` fails with `BadUrl` if the URL cannot be read or is not `http` or `https`. If no answer came, `open` fails with `Refused` if the server refused the connection, `NameNotFound` if the name of the server was not found, `TimedOut` if the platform stopped waiting for an answer, and `Closed` if the connection was closed before the answer was whole; `read` fails with `Closed` and `TimedOut` in the same way. Another reason, such as a certificate that was not accepted, or a browser that does not say why, gives `NoAnswer`. Each of these holds the message of the system; that of `NoAnswer` starts with the words `no answer came`. The `Display` text of such an `HttpError` starts with the URL and words that say what happened, and gives the message of the system after them in parentheses.\n- In a browser, a URL without a scheme, such as `/notes`, is read relative to the address of the page, as `fetch` does. Where there is no page, as under Node, it fails with `BadUrl`, and the `Display` text of a URL that starts with `/`, `.`, `?`, or `#` says that it needs a page.\n- Answers that point to another address are followed. The names of headers are compared without regard to upper and lower case. `header` gives the value of the first header with a name, and `header_values` the values of all of them, in order. `with_header` replaces all headers with the name by one, at the place of the first one or at the end; `add_header` adds one at the end and keeps those with the same name, for a header that HTTP allows several times. `Request` and `Response` implement `HasHeaders`, which these four functions use. `text` fails with `NotText` if the body is not UTF-8.\n- The operations wait (`[EFF-20]`): other tasks run meanwhile, a request ends when its task is cancelled, and `async.timeout` gives a request a time limit.\n- The target decides the version of HTTP, the encryption, and compression, and takes them from the platform or a library that others maintain. A target MAY refuse or add headers, as a browser does.\n- `stream`, `number`, `status`, and `headers` let an own handler of `Http` make and read its streams, as a test does.\n- `encode_query(pairs)` writes a query without its `?`, as in `q=tea%20%26%20cake&page=2`: each name and value is written in UTF-8, and every byte other than a letter of English, a digit, `-`, `_`, `.`, and `~` becomes `%` and two hex digits in upper case, so a space is `%20` and `+` is `%2B`. `=` comes between a name and its value, and `&` between pairs. `encode_segment` writes one segment of a path in the same way, so `/` is `%2F`. `decode_segment` reads `%` codes and leaves `+` as it is; a `%` code that cannot be read stays as it is, and if the bytes are not UTF-8, the whole text stays as it is.\n- `Method` implements `Display` with the name that HTTP uses: `GET`, `HEAD`, `POST`, `PUT`, `PATCH`, `DELETE`, and `OPTIONS`." };
    /// `PRG-17`
    pub const PRG_17: Self = Self { id: "PRG-17", text: "**`Net`:**\n```ml\npub effect Net {\n  fn listen(address: String) -> Listener does Fail[NetError]\n  fn accept(listener: local Listener) -> Connection does Fail[NetError]\n  fn connect(address: String) -> Connection does Fail[NetError]\n  fn read(connection: local Connection, count: usize) -> Array[u8] does Fail[NetError]\n  fn write(connection: local Connection, bytes: Array[u8]) -> Unit does Fail[NetError]\n  fn close(connection: Connection) -> Unit\n  fn stop(listener: Listener) -> Unit\n}\n\npub opaque type Listener = { number: i32, address: String }\npub opaque type Connection = { number: i32, peer: String }\n\npub type NetError = { address: String, problem: NetProblem }\npub type NetProblem = BadAddress | InUse | Refused | NotAllowed | Closed | Other(String)\n```\n\n| Function | Type |\n|---|---|\n| `serve[E]` | `fn(String, kept fn(Connection) -> Unit does (Net, Async, E)) -> Unit does (Net, Async, Fail[NetError], E)` |\n| `with_connection[T, E]` | `fn(String, fn(local Connection) -> T does (Net, E)) -> T does (Net, Fail[NetError], E)` |\n| `read_line` | `fn(local Connection) -> Option[String] does (Net, Fail[NetError])` |\n| `write_text` | `fn(local Connection, String) -> Unit does (Net, Fail[NetError])` |\n| `address` | `fn(local Listener) -> String` |\n| `peer` | `fn(local Connection) -> String` |\n| `listener`, `connection`, `number` | For an own handler of `Net`: make a listener from a number and an address, make a connection from a number and the address of the other side, and read the number of a connection |\n\n```ml\nfn main() -> Unit does Net, Async, Console, Fail[NetError] {\n  net.serve(\"127.0.0.1:8080\", fn(connection) {\n    defer Net.close(connection)\n    while let Some(line) = net.read_line(connection) { net.write_text(connection, \"${line}\\n\") }\n  })\n}\n```\n- An address is a host and a port with `:` between them, as in `127.0.0.1:8080`, `localhost:80`, or `[::1]:80`. Port 0 in `listen` lets the system choose, and `address(listener)` says which port it chose.\n- `listen` starts to take connections (TCP). `accept` waits for the next one. `connect` opens a connection to another program. `read` gives the next bytes, at most `count`, and at least one unless the other side has ended its sending; then the array is empty. `write` returns when the system has taken all bytes. `close` ends a connection, and `stop` a listener; using either afterwards, or ending it twice, is a panic.\n- `serve` listens, and starts a task for each connection in a scope of its own (`[EFF-21]`), so that a slow connection does not hold up the others. A failure in one connection's task that the function does not handle ends `serve` as `[EFF-35]` says; a server that should go on handles failures inside the function. `serve` ends only by a failure or by being cancelled, and then stops the listener and cancels the tasks.\n- `read_line` gives the next line without its line end, as `Files.read_line` does, and `None` when the other side has ended.\n- `listen` fails with `InUse` if the port is taken and `NotAllowed` if the program may not use it; `connect` fails with `Refused` if nobody listens; `read` and `write` fail with `Closed` if the connection was lost. `BadAddress` says the address cannot be read or its name was not found.\n- The operations wait (`[EFF-20]`): other tasks run meanwhile, and cancelling a task ends its wait. Connections and listeners that are open when `main` ends are closed (`[PRG-05]`).\n- Where a program cannot open such connections, as in a browser, `listen` and `connect` fail with `NotAllowed`. Encrypted connections are not part of this rule; `Http` has them." };
    /// `PRG-18`
    pub const PRG_18: Self = Self { id: "PRG-18", text: "**A web server:** `HttpServer` answers requests:\n```ml\npub effect HttpServer {\n  fn listen(address: String) -> Server does Fail[HttpError]\n  fn next(server: local Server) -> Asked does Fail[HttpError]\n  fn answer(asked: Asked, response: Response) -> Unit does Fail[HttpError]\n  fn stop(server: Server) -> Unit\n}\n\npub opaque type Server = { number: i32, address: String }\npub opaque type Asked = { number: i32, request: Request, from: String }\n```\n\n| Function | Type |\n|---|---|\n| `serve[X: Display, E]` | `fn(String, kept fn(Request) -> Response does (Async, Fail[X], E)) -> Unit does (HttpServer, Async, Fail[HttpError], E)` |\n| `response` | `fn(u16, String) -> Response` |\n| `path`, `query` | `fn(Request) -> String`, and `fn(Request, String) -> Option[String]` |\n| `request_of`, `from`, `address` | `fn(local Asked) -> Request`, `fn(local Asked) -> String`, `fn(local Server) -> String` |\n| `server`, `asked` | For an own handler of `HttpServer`: make a server from a number and an address, and a waiting request from a number, a request, and the address it came from |\n\n```ml\nfn main() -> Unit does HttpServer, Async, Fail[HttpError] {\n  http.serve(\"127.0.0.1:8080\", fn(request) {\n    if request.path() == \"/hello\" { http.response(200, \"hello\") } else { http.response(404, \"not found\") }\n  })\n}\n```\n- These four operations are operations of the effect `HttpServer` in `std/http`; `Http` of `[PRG-16]` is the client. The address is written as for `Net` (`[PRG-17]`), and port 0 lets the system choose; `address(server)` says which.\n- `listen` starts to take requests. `next` waits for the next request, with its whole body. A request body is read whole, at most 16 MB; a larger one is answered with status 413 and an empty body without reaching the program. A request with a method other than the seven of `Method` is answered with status 501 and an empty body without reaching the program. `answer` sends the response for it; each request is answered once, and answering twice is a panic. `stop` ends the server: requests that are not answered yet get no answer, and using the server afterwards is a panic. An `answer` after `stop` does nothing. Bodies in parts are in `[PRG-19]`.\n- In a `Request` that came in, `url` is the path with the query, as in `/books?id=7`. `path` gives the part before `?` as it came, with its `%` codes, so that `%2F` in a segment is not taken for `/`; `decode_segment` reads a segment after the path is split at `/`. `query(request, name)` gives the first value with that name, with `%` codes and `+` read as the characters they stand for; a `%` code in the query that cannot be read stays as it is, and a name or value whose bytes are not UTF-8 stays as it is.\n- `serve` listens, and starts a task for each request (`[EFF-21]`) that calls the function and answers with its result. The failure `Fail[X]` of the function is handled by `serve`, so it is not one of the effects of `serve`; a function without `Fail` fits too, and `X` is then `Never` (`[EFF-09]`). If the function fails or panics, that request is answered with status 500 and an empty body; a failure is written to the standard error output with its `Display` text when that is known, and otherwise saying that a request failed and giving the path of the request; the server goes on; a panic ends the program as every panic does. `serve` ends only by being cancelled or when `listen` or `next` fails, and then stops the server.\n- `response(status, text)` makes a response with the text as UTF-8 and the header `content-type: text/plain; charset=utf-8`. The functions for headers of `[PRG-16]` work on a `Response` as on a `Request`.\n- `listen` fails with `InUse` if the port is taken, `NotAllowed` if the program may not listen, as in a browser, `BadUrl` if the address cannot be read, and `NoAnswer` with the message of the system for another reason. `HttpProblem` has these variants for it.\n- The target takes the reading of requests, the versions of HTTP, and connections that stay open from the platform or a library that others maintain. Encryption is not part of this rule: a server that the world can reach stands behind a program that does it." };
    /// `PRG-19`
    pub const PRG_19: Self = Self { id: "PRG-19", text: "**Bodies in parts:** A web server can read the body of a request in parts and send the body of its answer in parts, and the client can send the body of a request in parts. So a large file, a long answer, or events over time are never in memory at once:\n```ml\npub effect HttpParts {\n  fn listen(address: String) -> Server does Fail[HttpError]\n  fn answer(asked: Asked, status: u16, headers: Array[Header]) -> Writer does Fail[HttpError]\n  fn send(request: Request) -> Writer does Fail[HttpError]\n  fn write(writer: local Writer, bytes: Array[u8]) -> Unit does Fail[HttpError]\n  fn end(writer: local Writer) -> Unit does Fail[HttpError]\n  fn reply(writer: local Writer) -> Stream does Fail[HttpError]\n  fn stop(writer: Writer) -> Unit\n}\n\npub opaque type Writer = { number: i32 }\n```\n\n| Function | Type |\n|---|---|\n| `serve_in_parts[X: Display, E]` | `fn(String, kept fn(Request) -> Response does (Async, Fail[X], E)) -> Unit does (HttpServer, HttpParts, Async, Fail[HttpError], E)` |\n| `body_stream` | `fn(Request) -> Stream` |\n| `response_stream[E]` | `fn(u16, Array[Header], fn(local Writer) -> Unit does (HttpParts, Fail[HttpError], E)) -> Response does (HttpParts, Fail[HttpError], E)` |\n| `send_stream[E]` | `fn(Request, fn(local Writer) -> Unit does (HttpParts, Fail[HttpError], E)) -> Response does (Http, HttpParts, Fail[HttpError], E)` |\n| `write` | `fn(local Writer, Array[u8]) -> Unit does (HttpParts, Fail[HttpError])` |\n| `write_text` | `fn(local Writer, String) -> Unit does (HttpParts, Fail[HttpError])` |\n| `writer`, `writer_number` | For an own handler of `HttpParts`: make a writer from a number, and read the number of a writer |\n\n```ml\nfn answer(request: Request) -> Response does Http, HttpParts, Async, Fail[HttpError] {\n  if request.path() == \"/upload\" {\n    let body = http.body_stream(request)\n    let mut total: usize = 0\n    let mut part = Http.read(body, 65536)\n    while part.len() > 0 {\n      total = total + part.len()\n      part = Http.read(body, 65536)\n    }\n    http.response(200, \"${total} bytes\")\n  } else {\n    let headers = [Header { name: \"content-type\", value: \"text/event-stream\" }]\n    http.response_stream(200, headers, fn(out) {\n      for second in 1..11 {\n        out.write_text(\"data: ${second}\\n\\n\")\n        Async.sleep(Duration.seconds(1))\n      }\n    })\n  }\n}\n\nfn main() -> Unit does Http, HttpParts, HttpServer, Async, Fail[HttpError] {\n  http.serve_in_parts(\"127.0.0.1:8080\", answer)\n}\n```\n- `HttpParts` is an effect of its own, so a handler of `Http` or `HttpServer` needs no clauses for it (`[EFF-39]`). Its operations wait (`[EFF-20]`), and the whole bodies of `[PRG-16]` and `[PRG-18]` stay as they are.\n- `listen` starts to take requests as `HttpServer.listen` does, and the server is used with the operations of `HttpServer`. On such a server, `HttpServer.next` gives a request as soon as its head has come, with an empty `body`, and the size of the body has no limit. `serve_in_parts` is `serve` on such a server.\n- `body_stream(request)` gives the body of the request as a `Stream` with status 0 and the headers of the request, which `Http.read` reads as in `[PRG-16]`. Reading it slowly makes the client wait. The number of the stream is that of the `Asked`, so an own handler of `Http` can read it. Its use ends when the request function returns, and `Http.close` ends it earlier. On a server of `HttpServer.listen`, the body was read whole, and reading the stream is a panic.\n- Only the program limits a body that it reads in parts. To refuse one that is too large, the function answers, for example with status 413, before it has read all of it: after looking at its `content-length` header, or after counting the bytes. The rest of the body is then not read, and the connection is closed after the answer. The 16 MB limit of `[PRG-18]` stays for a server of `HttpServer.listen`.\n- `response_stream(status, headers, body)` sends the status and the headers at once with `answer`, calls `body` with a `Writer` in the same task, and ends the answer with `end` when `body` returns. It gives a response with the status, the headers, and an empty body, which `serve` does not send again. Without a `content-length` header, the body is sent in chunks, as HTTP/1.1 does, so it can be as long as the function wants, as for events that a server sends over time (`text/event-stream`).\n- `body_stream` and `response_stream` work on the request whose function runs in this task: the task that `serve` or `serve_in_parts` started for it, or a task started inside the function. Elsewhere, they panic. `body_stream` panics as well if `request` has another method or URL, and `response_stream` if the request is answered already.\n- `write(out, bytes)` takes all of the bytes, and returns when the platform can take more. So a client that reads slowly makes `body` wait, and does not fill the memory. When its wait is cancelled, as by `async.timeout`, the bytes are taken all the same, and the writer can be used again. `write_text` writes the text as UTF-8. `end` ends the body, so the other side sees it whole. `stop` ends the use of a writer: if the body was not ended, it is broken off, so the other side sees that it is not whole. Using a writer after `stop`, writing after `end`, or stopping it twice is a panic.\n- If `body` fails or panics, or its task is cancelled, the writer is stopped before the body is ended. A failure is written to the standard error output as `serve` writes one, and no status 500 is sent, because the status went out already.\n- If the client goes away before the answer is whole, `write` and `end` fail with `Closed`, and the task of the request is cancelled (`[EFF-21]`), so its `defer` expressions run. This holds for every request of `serve` and `serve_in_parts`. When `serve` ends, it cancels the tasks of its requests, also those that send a body in parts, and closes their connections.\n- `send_stream(request, body)` sends the head of the request with `send`, calls `body` with a writer for the body of the request, waits for the answer with `reply`, and reads the answer whole as `http.send` does. The `body` field of `request` is not sent. `reply` ends the body if it was not ended, and waits for the status and the headers of the answer. Without a `content-length` header, the body is sent in chunks. Because the connection is made while the body is written, a failure of `[PRG-16]`, such as `Refused`, can come from `send`, `write`, or `reply`. A `Get` or `Head` request has no body, and `send` fails with `NoAnswer` for one.\n- In a browser, `fetch` can send a body in parts only over HTTP/2, and not in every browser, and it does not say beforehand whether it can. So where the platform is not Node, `send` fails with `NotAllowed`, as `listen` does.\n- `writer` and `writer_number` let an own handler of `HttpParts` make and read its writers, as a test does." };
    /// `PKG-01`
    pub const PKG_01: Self = Self { id: "PKG-01", text: "A package is a directory with a file `asterion.toml`, and its modules are in `src/`.\n```toml\n[package]\nname = \"shop\"\nversion = \"1.4.0\"\n\n[dependencies]\nshop_api = { path = \"../shop_api\" }\n```\nA path is relative to the directory of the file. The name of a dependency SHALL be the `name` of the package at its path. A directory without `asterion.toml` is a package without a name and without dependencies. A package that is reached by two paths is one package. Two different packages with the same name in one program are an error, and so are packages that depend on each other in a circle. A key that no rule describes is an error.\n\nA version is three numbers. Which of them a change to the package raises is in `[PKG-14]`. A version that is not finished MAY have a tag after `-`, such as `2.0.0-beta.1`. It comes before the version without the tag. Tags are compared part by part, numbers by their value and before text. The version MAY be left out, except in a package that comes from Git (`[PKG-13]`)." };
    /// `PKG-18`
    pub const PKG_18: Self = Self { id: "PKG-18", text: "**Dependencies for tests:** `[dev_dependencies]` lists packages in the same way as `[dependencies]`. Only test files (`[MOD-03]`) MAY import them. A name SHALL NOT be in both tables. The `[dev_dependencies]` of a dependency are ignored." };
    /// `PKG-02`
    pub const PKG_02: Self = Self { id: "PKG-02", text: "Package names follow the rules for module names (`[LEX-07]`). `std` is not a name for a package or for a top-level module of one." };
    /// `PKG-04`
    pub const PKG_04: Self = Self { id: "PKG-04", text: "A **workspace** is a directory whose `asterion.toml` lists several packages. They share one lock file and one set of dependency versions.\n```toml\n[workspace]\npackages = [\"shop\", \"shop_api\", \"tools/check\"]\n```\n- Each entry is a directory inside the workspace that holds a package. The file of a workspace has this list and nothing else, so a workspace is not a package, and a workspace is not in the list of another one. A package in the list is not below another workspace inside of this one, because it would belong to that one.\n- A package belongs to the nearest workspace above it, if that one lists it. The `asterion.lock` of all packages of a workspace is the one next to the file of the workspace (`[PKG-08]`); they have none of their own.\n- A package from Git has one commit in the whole workspace. Packages of the workspace that name different commits of it are an error.\n- `asterion update` writes the lock file for all packages of the workspace, wherever it is started.\n- `asterion test`, `asterion build`, and `asterion audit` for the directory of the workspace run for each of its packages, in the order of the list. The other commands need one package.\n- The packages of a workspace use each other by `path`, like other packages. `[trust]` stays with each program (`[PKG-11]`)." };
    /// `PKG-20`
    pub const PKG_20: Self = Self { id: "PKG-20", text: "**A new package:** `asterion new <name>` makes the directory `<name>` with a package of that name in it. `asterion init` makes one in the current directory, and the name of the directory is the name of the package. Either writes:\n- `asterion.toml` with `name` and the version `0.1.0`, and no dependencies;\n- `src/main.ast` with a `main` that prints a greeting, and a test. With `--library`, `src/lib.ast` with a public function and a test instead, and no `main`. With `--page`, a page (`[PKG-21]`) instead: `src/main.ast` with a `main` that puts text on the page and counts the clicks on a button, through foreign functions in `src/page.js` (`[FFI-12]`), and a test that needs no browser. A comment of the file says that part 8 of `docs/1-language.md` writes pages with the library `ui` instead, which a generated package does not depend on, as `ui` is an example of the repository and its place is not decided;\n- `.gitignore` with `dist/`, which `asterion build` writes (`[PKG-19]`).\n\nA name that is not the name of a package (`[PKG-02]`) is an error, and so is a `<name>` that exists, or an `asterion.toml` in the directory of `asterion init`. Then nothing is written. `asterion init` keeps every file that exists. Inside a workspace folder, `asterion new` and `asterion init` add the package's path to `packages` in the workspace's `asterion.toml`, keeping the file's formatting and comments (`[PKG-04]`). Neither command uses the network, and neither writes outside the directory except for that workspace file." };
    /// `PKG-05`
    pub const PKG_05: Self = Self { id: "PKG-05", text: "The first part of an import path may be the name of a dependency. `import postgres/pool` is the module `src/pool.ast` of `postgres`, and `import postgres` is its `src/lib.ast`. `std` is the standard library and always available. A dependency and a top-level module with the same name are a compile-time error." };
    /// `PKG-06`
    pub const PKG_06: Self = Self { id: "PKG-06", text: "Only `pub` declarations can be imported from another package, and only from packages listed as dependencies. Dependencies of dependencies are not available. The tests of a dependency do not run with the tests of the package that uses it." };
    /// `PKG-09`
    pub const PKG_09: Self = Self { id: "PKG-09", text: "A package MAY declare layers. The compiler then rejects imports that cross them in the wrong direction, so the intended architecture cannot erode:\n```toml\n[layers]\ndomain = { modules = [\"domain\"], uses = [], packages = [\"shop_api\"] }\napp = { modules = [\"app\"], uses = [\"domain\"] }\nadapters = { modules = [\"adapters\"], uses = [\"domain\", \"app\"], foreign = true }\n```\n- A name in `modules` covers that module and everything below it. Every module except `main`, `lib`, and test files SHALL be in exactly one layer.\n- A module may import from its own layer and the layers listed in `uses`. `main`, `lib`, and test files may import from all of them.\n- `packages` lists the dependencies a layer may import, besides the standard library. Without it, all are allowed.\n- Only layers with `foreign = true` may contain `extern` declarations. `main`, `lib`, and test files are in no layer, so they have none in a package with layers." };
    /// `PKG-13`
    pub const PKG_13: Self = Self { id: "PKG-13", text: "A dependency comes from a directory (`path`) or from a Git repository with a fixed commit (`git`, `commit`):\n```toml\n[dependencies]\nui   = { path = \"../ui\" }\njson = { git = \"https://example.com/json.git\", commit = \"4f2a9c0d4f2a9c0d4f2a9c0d4f2a9c0d4f2a9c0d\" }\n```\nThe commit is given by its full ID. The name of a branch or a short ID is an error, because it can mean other content later. If the package is not the repository itself, `path` gives its directory in the repository. That directory, and every `path` dependency of a package from Git, SHALL be inside the fetched commit and not behind a link. Fetching a package runs nothing from it: its files are taken as they are in the commit, and no filter of Git changes them. The repository is reached by `http`, `https`, `ssh`, `git`, or as a directory, and in no other way, whatever the settings of Git say, because Git runs a program for every other one. A package from Git SHALL have a version. A package from Git in which the paths of two files differ only in upper and lower case is an error, because not every system can hold both." };
    /// `PKG-08`
    pub const PKG_08: Self = Self { id: "PKG-08", text: "`asterion.lock`, next to the `asterion.toml` of the program that is built, records the version, the commit, and the content hash of every package from Git, including indirect ones. Builds use it unchanged, and only add packages that it does not have yet; only `asterion update` changes what it says about a package. A package whose content does not match its hash is rejected before any of its files is used. The hash is SHA-256." };
    /// `PKG-10`
    pub const PKG_10: Self = Self { id: "PKG-10", text: "Fetching, checking, or building a package SHALL NOT run any code from it. There are no build scripts or install hooks." };
    /// `PKG-11`
    pub const PKG_11: Self = Self { id: "PKG-11", text: "A package that contains `extern` declarations can do things its effect rows do not show. The program being built SHALL list every such dependency whose foreign code is in what is built, including indirect ones; otherwise the build fails:\n```toml\n[trust]\nforeign = [\"postgres\", \"kafka\"]\n```\nThe foreign code of a dependency is in what is built when the program reaches one of its `extern` functions. The program starts at `main` for `asterion build`, `run`, and `dev`, and at each of its own tests for `asterion test`; the tests of its dependencies are not built. From there, it reaches every function that reached code calls or uses as a value, also inside a closure or a clause of a handler; every top-level `let` value that reached code uses, and the code of that value; a function of an implementation that reached code calls, and every function of an implementation that reached code passes on for a bound of a type parameter, because the function with the bound can call any of them; and the function that writes a failure of `main` as text (`[PRG-05]`). Nothing else is built, and a file of foreign code is loaded only when one of its functions is reached. A package that is compiled with nothing to start from, such as one without `main` for `asterion build` or `asterion publish --check`, or without tests for `asterion test`, counts every dependency with `extern` declarations as reached. A call that is added to the program can make the next build ask for trust; the message names the dependency, the `extern` function, and the shortest way to it from `main` or a test.\n\nThe standard library is trusted. Only the list of the program that is built counts, not those of its dependencies. A name in the list that is not a dependency with `extern` declarations is an error, so that a package is not trusted before it needs it. A dependency with `extern` declarations that the program does not reach MAY be in the list, because `asterion test` and `asterion build` of the same program reach different code." };
    /// `PKG-12`
    pub const PKG_12: Self = Self { id: "PKG-12", text: "`asterion audit` lists each dependency with the system effects its public functions use and whether it contains `extern` declarations. For a dependency that does, it also says whether `main` reaches one of them, and the shortest way there (`[PKG-11]`)." };
    /// `PKG-19`
    pub const PKG_19: Self = Self { id: "PKG-19", text: "**A build says what went into it:** `asterion build` writes the file `dist/build.json` next to what it built. The file names:\n- the version of the compiler, the target, and `library`: the SHA-256 of the standard library and of the code that the compiler adds to every program;\n- the name and the version of the program;\n- `effects`: the system effects in the row of `main`, which is everything the program can do to the outside world (`[PRG-03]`), and `foreign`: whether the build contains foreign code, which can do more (`[PKG-11]`);\n- every package in the program, with its version, the system effects that its public functions use, whether it has `extern` declarations, and whether only tests use it. A package from Git also has its address, its commit, and its hash (`[PKG-08]`);\n- `input`: one SHA-256 of everything that the build read, which is the version of the compiler, its `library`, the target, and the name and the content of every source file and every file of foreign code;\n- `output`: the SHA-256 of every file that the build wrote into `dist`, except this one. A build removes the files that an earlier build wrote there and that it does not write itself, so `dist` is the same after the first build and after a later one.\n\nTwo builds with the same `input` SHALL have the same `output` (`[ARC-25]`). So anyone can check a build that someone else made, by building it again and comparing. The file itself is the same for the same build, and contains no time and no path of the machine." };
    /// `PKG-14`
    pub const PKG_14: Self = Self { id: "PKG-14", text: "**Changes are compared:** `asterion publish --check --against <folder>` compares the public declarations of a package with those of an earlier state of it in `<folder>`. It reports which number of a version the change needs, and why, and publishes nothing. If both states have a version, it fails when the version of the package is lower than the change needs.\n\n| Change | Number |\n|---|---|\n| Removing or changing a public declaration, including any change to an effect row | first |\n| Adding a variant, a field of a record that is not `opaque`, an effect operation, or a trait function without a default | first |\n| Taking the default away from a trait function | first |\n| Containing `extern` declarations for the first time | first |\n| Moving to an incompatible version of a dependency whose declarations appear in the public ones | first |\n| Public functions use a system effect for the first time | second |\n| Adding a public declaration | second |\n| Everything else | third |\n\nA change that the compiler cannot show to be harmless counts as a change of the first number. The names of parameters are part of a function, because a call can use them (`[EXP-08]`). The names of type parameters and the order of the effects in a row are not. An implementation is a public declaration if other packages can name its trait and its type.\n\nAfter a change of the first number, the first number goes up, and the other two are 0. After a change of the second number, the second one goes up, and the third is 0. Two versions are compatible if they have the same first number, and before `1.0.0` the same first two. Before `1.0.0`, each number does the work of the one in front of it: `0.4.2` becomes `0.5.0` after a change of the first number, and `0.4.3` after one of the second. A version with a tag promises nothing until it is finished: from `2.0.0-beta.1` to a later version with the numbers `2.0.0`, every change is allowed. Compared with other versions, it counts as its three numbers." };
    /// `PKG-17`
    pub const PKG_17: Self = Self { id: "PKG-17", text: "**Updates are compared:** When `asterion update` moves a package from Git to another commit, it compares the two commits by the table of `[PKG-14]`, and lists each change with the number it needs. The list also says when the public functions of the package use a system effect for the first time, and when it contains `extern` declarations for the first time. The versions are read in the order of the move: the new commit needs the version that the changes ask for after the version of the old commit. So a package that changed, and that kept its version or moves back to a lower one, changed more than its versions say. If the package changed more than its two versions say, nothing is updated. `asterion update --accept <name>` updates such a package anyway." };
    /// `PKG-21`
    pub const PKG_21: Self = Self { id: "PKG-21", text: "**A page:** `asterion build` also writes `dist/index.html`, a page that loads `main.js`, unless the directory of the package has a file `index.html`. That file is then the page, and the build leaves it as it is. So a program needs no HTML to run in a browser, and Node does not read the file. A package does not say whether it is for a browser or for Node: the same build is for both, as `dist/package.json` is only for Node." };
    /// `PKG-22`
    pub const PKG_22: Self = Self { id: "PKG-22", text: "**Working on a page:** `asterion dev [<directory>]` builds the package as `asterion build` does, and serves its directory at `http://127.0.0.1:<port>/` until it is ended with Ctrl-C:\n- The port is 8080, or the next one that is free. `--port <number>` chooses one, and it is an error if that one is taken. The address is printed once, when the server starts.\n- A path is a file in the directory. `/` is `index.html`; if the package has none, `/` leads to `/dist/` (`[PKG-21]`). A path to a directory is its `index.html`. A path that leaves the directory, with `..` or through a link, is refused with the status 403, and a file or directory whose name starts with `.` is not served. The type of a file is said by its extension, and the browser is told not to keep a copy.\n- Every HTML file is served with a short script added, which no file on disk contains. It keeps a connection open to the server, so that the page loads again after each good build, and shows the messages of a failed build over the page.\n- The server watches `asterion.toml` and the files in `src/` of the package and of every dependency from a directory (`[PKG-13]`), and the files directly in the directory of the package, such as `index.html`. Files whose names start with `.` or end with `~`, as editors keep them, are not watched. It compares their times of change and sizes several times a second. After a change it builds again. A good build loads open pages again. A failed build prints its messages as `asterion build` does and shows them in open pages until the next good build; meanwhile the files of the last good build are served.\n- `--api <url>` names a server, such as `http://127.0.0.1:8082`, that gets every request that the directory has no file for, and every request other than `GET` and `HEAD`, with the path of the request after the path of `<url>`. Its answer is passed back as it is. So a page can use relative URLs (`[PRG-16]`) for both its files and its server. Without `--api`, such a request gets the status 404 or 405. If the server cannot be reached, the status is 502.\n- The command needs one package, not a workspace (`[PKG-04]`). It starts no other program, and when it ends, nothing is left of it but what the builds wrote into `dist`." };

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
        Self::MOD_21,
        Self::MOD_18,
        Self::MOD_19,
        Self::MOD_20,
        Self::MOD_22,
        Self::MOD_23,
        Self::MOD_30,
        Self::TYP_01,
        Self::TYP_02,
        Self::TYP_03,
        Self::TYP_04,
        Self::TYP_06,
        Self::TYP_07,
        Self::TYP_09,
        Self::TYP_10,
        Self::TYP_11,
        Self::TYP_40,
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
        Self::TYP_27,
        Self::TYP_28,
        Self::TYP_29,
        Self::TYP_30,
        Self::TYP_32,
        Self::TYP_33,
        Self::TYP_43,
        Self::TYP_44,
        Self::TYP_45,
        Self::TYP_46,
        Self::TYP_47,
        Self::TYP_53,
        Self::TYP_57,
        Self::TYP_58,
        Self::TYP_59,
        Self::TYP_60,
        Self::TYP_61,
        Self::TYP_54,
        Self::TYP_55,
        Self::TYP_56,
        Self::TYP_26,
        Self::TYP_42,
        Self::TYP_39,
        Self::TYP_48,
        Self::TYP_49,
        Self::TYP_62,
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
        Self::EFF_45,
        Self::EFF_37,
        Self::EFF_38,
        Self::EFF_11,
        Self::EFF_12,
        Self::EFF_39,
        Self::EFF_13,
        Self::EFF_14,
        Self::EFF_16,
        Self::EFF_30,
        Self::EFF_17,
        Self::EFF_40,
        Self::EFF_19,
        Self::EFF_18,
        Self::EFF_20,
        Self::EFF_41,
        Self::EFF_26,
        Self::EFF_21,
        Self::EFF_22,
        Self::EFF_31,
        Self::EFF_35,
        Self::EFF_36,
        Self::EFF_46,
        Self::EFF_24,
        Self::EFF_47,
        Self::MODE_01,
        Self::MODE_02,
        Self::MODE_03,
        Self::MODE_36,
        Self::MODE_04,
        Self::MODE_05,
        Self::MODE_06,
        Self::MODE_41,
        Self::MODE_17,
        Self::MODE_20,
        Self::MODE_30,
        Self::MODE_25,
        Self::MODE_26,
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
        Self::EXP_50,
        Self::EXP_12,
        Self::EXP_13,
        Self::EXP_49,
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
        Self::EXP_25,
        Self::EXP_26,
        Self::EXP_27,
        Self::EXP_28,
        Self::EXP_29,
        Self::EXP_30,
        Self::EXP_48,
        Self::EXP_32,
        Self::EXP_33,
        Self::EXP_34,
        Self::EXP_35,
        Self::EXP_36,
        Self::EXP_38,
        Self::EXP_39,
        Self::EXP_40,
        Self::EXP_41,
        Self::EXP_42,
        Self::FFI_01,
        Self::FFI_02,
        Self::FFI_03,
        Self::FFI_04,
        Self::FFI_22,
        Self::FFI_23,
        Self::FFI_27,
        Self::FFI_12,
        Self::ARC_02,
        Self::ARC_28,
        Self::ARC_04,
        Self::ARC_22,
        Self::ARC_21,
        Self::ARC_05,
        Self::ARC_06,
        Self::ARC_20,
        Self::ARC_25,
        Self::ARC_24,
        Self::ARC_18,
        Self::GRM_01,
        Self::GRM_02,
        Self::GRM_03,
        Self::GRM_04,
        Self::GRM_05,
        Self::GRM_06,
        Self::GRM_07,
        Self::GRM_22,
        Self::GRM_09,
        Self::GRM_10,
        Self::GRM_11,
        Self::GRM_12,
        Self::GRM_13,
        Self::GRM_23,
        Self::GRM_14,
        Self::GRM_15,
        Self::GRM_16,
        Self::GRM_17,
        Self::GRM_18,
        Self::GRM_19,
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
        Self::PRG_11,
        Self::PRG_12,
        Self::PRG_13,
        Self::PRG_14,
        Self::PRG_15,
        Self::PRG_16,
        Self::PRG_17,
        Self::PRG_18,
        Self::PRG_19,
        Self::PKG_01,
        Self::PKG_18,
        Self::PKG_02,
        Self::PKG_04,
        Self::PKG_20,
        Self::PKG_05,
        Self::PKG_06,
        Self::PKG_09,
        Self::PKG_13,
        Self::PKG_08,
        Self::PKG_10,
        Self::PKG_11,
        Self::PKG_12,
        Self::PKG_19,
        Self::PKG_14,
        Self::PKG_17,
        Self::PKG_21,
        Self::PKG_22,
    ];
}
