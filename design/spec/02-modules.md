# 02 — Modules, Visibility & Opaque Types

## 1. File-to-Module Mapping
- **[MOD-01]** Each `.ast` source file defines exactly one module; the module path is derived from the file path relative to the package source root (e.g., `src/domain/order.ast` maps to `domain/order`).
- **[MOD-02]** Nested inline `module { ... }` blocks inside a file are NOT permitted in v1; file boundaries are module boundaries.
- **[MOD-03]** Test files MAY live alongside source files (e.g., `order_test.ast`) or in a dedicated `tests/` directory; test modules MAY import internal (`pub(pkg)`) or public items per `[MOD-10]`.

## 2. Acyclic Dependency Graph
- **[MOD-04]** Module imports SHALL form a directed acyclic graph (DAG) across the entire workspace.
- **[MOD-05]** If module `A` transitively imports module `A`, the compiler SHALL reject the build and emit the full cycle path (e.g., `order -> billing -> user -> order`).
- **[MOD-06]** Mutually recursive types or functions SHALL be defined within the same module.

## 3. Imports & Resolution
- **[MOD-07]** All `import` declarations SHALL appear at the top of the file before any other declarations.
- **[MOD-08]** Imports are qualified by default (`import domain/order` binds `order`); selective unqualified imports (`import domain/order.{Order, confirm}`) and aliases (`import domain/order as ord`) are permitted. A selective import also binds the module's own name, so `order.replay` works after `import domain/order.{Order}`. If two imports, or an import and a declaration, give the same name, it is a compile-time error; use an alias.
- **[MOD-24]** **Looking up names:** Local variables come first, then the module's own declarations and imports, then the prelude. A local variable therefore hides a module of the same name: after `let order = ...`, `order.total` is a field. Types, effects, and traits share one namespace within a module.
- **[MOD-28]** **Finding variants:** The variants of a type can be used wherever the type itself is imported or declared: after `import shop_api.{OrderStatus}`, `Open` is available, and after `import shop_api`, `shop_api.Open`. Variants are not imported on their own. `OrderStatus.Open` always works and is needed in two cases:
  - Several types have a variant with that name. Writing only `Open` is then a compile-time error.
  - A record type, an alias, or an `opaque` type that wraps another has the same name, which then means that type.
- **[MOD-29]** **No duplicate names:** Names SHALL be unique among the declarations of a module, the fields of a record or variant, the variants of a type, the operations of an effect, the functions of a trait or implementation, the parameters and the type parameters of a declaration, and the variables of a pattern. The alternatives of an or-pattern are separate patterns (`[EXP-13]`).
- **[MOD-09]** Wildcard imports (`import domain/order.*`) are NOT permitted; every unqualified symbol in scope SHALL be explicitly named.

## 4. Visibility
- **[MOD-10]** All top-level declarations (`fn`, `type`, `trait`, `effect`, `let`) are module-private by default.
- **[MOD-11]** Visibility modifiers:
  - *(none)*: visible only within the declaring module.
  - `pub(pkg)`: visible to all modules within the same package (including package tests), hidden from external packages.
  - `pub`: visible to all modules and external packages.
- **[MOD-12]** A declaration SHALL NOT mention a type, trait, or effect that is less visible than itself. A `pub` function, for example, cannot return a private or `pub(pkg)` type.

## 5. Opaque Types
- **[MOD-13]** An opaque type is declared with `pub opaque type Name = UnderlyingType` (or `pub(pkg) opaque type ...`).
- **[MOD-14]** Outside the declaring module, an opaque type is nominal: its name is visible, but its constructor, fields, variants, and underlying representation are private and inaccessible.
- **[MOD-15]** An opaque type is a distinct type inside its module too. Only there can its content be reached:
  - If it wraps another type, as in `opaque type Email = String`, its name creates and opens it: `Email(text)`, and `let Email(text) = email`.
  - If it is a record or sum type, its fields and variants can be used as usual.
- **[MOD-16]** At runtime, an opaque type wrapping a single underlying type SHALL have zero representation overhead (erased to the underlying layout).
- **[MOD-17]** An opaque type MAY selectively forward trait implementations from its underlying type via `deriving (Trait1, Trait2)`, provided the underlying type implements those traits. A trait with a function that returns a `Self` value, alone or inside another type, SHALL NOT be forwarded, because it could create values that skip the module's checks (e.g., `Add` or `Decode`).
- **[MOD-18]** Opaque types SHALL NOT implicitly coerce to or from their underlying type across module boundaries.
- **[MOD-21]** **Decoding opaque types:** An opaque type derives `Decode` by naming a validating function from its own module. The function SHALL be pure and return `Result[Name, X]`, where `X` implements `Display`. Its one parameter is the wrapped type, or the opaque type itself if that is a record or sum type. If it returns `Err`, decoding fails with that error. Plain `Decode` or `Codec` on an opaque type is a compile-time error.
  ```ml
  pub opaque type Email = String deriving (Eq, Encode, Decode(parse))

  pub fn parse(text: String) -> Result[Email, EmailError] {
    if text.contains("@") { Ok(Email(text)) } else { Err(MissingAt) }
  }
  ```

## 6. Prelude
- **[MOD-19]** A small prelude is imported into every module. It contains exactly:
  - **Types:** the primitive types, `Option`, `Result`, `Ordering`, `List`, `Array`, `Slice`, `Map`, `Set`, `Range`, and `Secret` (`[RMT-11]`), with the variants of `Option` and `Result`.
  - **Effect:** `Fail`.
  - **Traits:** `Eq`, `Ord`, `Hash`, `Debug`, `Display`, `Encode`, `Decode`, `Iter`, and the operator traits `Add`, `Sub`, `Mul`, `Div`, `Rem`, and `Neg`.
  - **Functions:** `panic`, `assert`, `copy` (`[MODE-39]`), and `trace` (`[TOL-04]`).
- **[MOD-20]** No I/O, clock, randomness, or environment effects SHALL exist in the prelude or as ambient globals.

## 7. Tests
- **[MOD-22]** `test "name" { ... }` declares a test at the top level of any module. Names SHALL be unique within a module. Tests can use private items of their own module and are left out of normal builds.
  ```ml
  test "parse rejects text without @" {
    assert(parse("jon") == Err(MissingAt))
  }
  ```
- **[MOD-23]** A test fails if it panics or if a `Fail` reaches the end of the test unhandled; otherwise it passes. `assert(condition)`, in the prelude, panics when the condition is false. All effects other than `Fail` SHALL be handled inside the test. The test runner, which is not part of the program, notices the panic and goes on with the next test.
- **[MOD-25]** **Property tests:** `forall` runs a test body for many generated inputs:
  ```ml
  test "reversing twice changes nothing" {
    Check.forall(|items: List[i32]| {
      assert(items.reverse().reverse() == items)
    })
  }
  ```
  - The input type SHALL implement `Arbitrary`, which can be derived. An opaque type implements it by hand, so that generated values pass its checks.
  - When an input fails, the runner searches for a smaller one that also fails, then reports it together with the seed that reproduces the run.
- **[MOD-27]** **Unchanged tests are skipped:** Because a test handles all its effects itself (`[MOD-23]`), it gives the same result until its code changes. `asterion test` therefore skips a test that passed before if neither the test nor anything it uses has changed, and reports how many it skipped. Code that the test uses is found through the compiler, not by file.
  - The compiler version, target, and build options count as part of the code. Tests that failed always run again, and so do tests that reach `extern` declarations outside the standard library.
  - Property tests use the same seed every time. `asterion test --all` runs every test and gives property tests a new seed.

## 8. Platform-Specific Files
- **[MOD-26]** A module MAY have a separate file for each platform: `clock.native.ast` and `clock.js.ast` both define the module `clock`. The suffixes are `native`, `js`, `browser`, and `node`; the last two are more specific than `js` and take priority over it.
  - All files of one module SHALL have the same public declarations and signatures.
  - A module without a file for the platform being built is a compile-time error only if something imports it.
