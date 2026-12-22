# 02 — Modules, Visibility & Opaque Types

## 1. File-to-Module Mapping
- **[MOD-01]** Each `.ast` source file defines exactly one module; the module path is derived from the file path relative to the package source root (e.g., `src/domain/order.ast` maps to `domain/order`).
- **[MOD-02]** Nested inline `module { ... }` blocks inside a file are NOT permitted in v1; file boundaries are module boundaries.
- **[MOD-03]** Test files MAY live alongside source files (e.g., `order_test.ast`) or in a dedicated `tests/` directory; test modules MAY import internal (`pub(pkg)`) or public items per `[MOD-10]`. A test file is a module whose name ends in `_test`, or one in the directory `tests/` next to `src/`, whose path starts with `tests/`. A directory `tests/` inside `src/` holds ordinary modules; a package with test files in `tests/` next to `src/` SHALL NOT also have it, because their paths would be the same. Test files are left out of normal builds, and only test files MAY import them. Those of a dependency are not read.

## 2. Acyclic Dependency Graph
- **[MOD-04]** Module imports SHALL form a directed acyclic graph (DAG) across the entire workspace.
- **[MOD-05]** If module `A` transitively imports module `A`, the compiler SHALL reject the build and emit the full cycle path (e.g., `order -> billing -> user -> order`).
- **[MOD-06]** Mutually recursive types or functions SHALL be defined within the same module.

## 3. Imports & Resolution
- **[MOD-07]** All `import` declarations SHALL appear at the top of the file before any other declarations.
- **[MOD-08]** Imports are qualified by default (`import domain/order` binds `order`); an import MAY give the module another name (`import domain/order as ord`), and MAY bring names with it that are then used without the module (`import domain/order with Order, confirm`), or both (`import domain/order as ord with Order`). An import with names also binds the module's own name, so `order.replay` works after `import domain/order with Order`. A long list of names goes on after `with` or after a `,` at the end of a line. If two imports, or an import and a declaration, give the same name, it is a compile-time error; use an alias.
- **[MOD-24]** **Looking up names:** Local variables come first, then the module's own declarations and imports, then the prelude. A local variable therefore hides a module of the same name: after `let order = ...`, `order.total` is a field. Types, effects, and traits share one namespace within a module.
- **[MOD-29]** **No duplicate names:** Names SHALL be unique among the declarations of a module, the fields of a record or variant, the variants of a type, the operations of an effect, the functions of a trait or implementation, the parameters and the type parameters of a declaration, and the variables of a pattern. The alternatives of an or-pattern are separate patterns (`[EXP-13]`).
- **[MOD-09]** Wildcard imports (`import domain/order with *`) are NOT permitted; every unqualified symbol in scope SHALL be explicitly named.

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
- **[MOD-17]** An opaque type MAY selectively forward trait implementations from its underlying type via `deriving (Trait1, Trait2)`, provided the underlying type implements those traits. A trait with a function that gives out a `Self` value SHALL NOT be forwarded, because it could create values that skip the module's checks. Such a function returns one, alone or inside another type (e.g., `Add`), fails with one, or calls a function that it was given with one.
- **[MOD-21]** **Decoding opaque types:** An opaque type derives `Decode` by naming a validating function from its own module. The function returns `Name`, and its only effect is `Fail[X]`, where `X` implements `Display`. Its one parameter is the wrapped type, or the opaque type itself if that is a record or sum type. If it fails, decoding fails with the `Display` text of that error as the problem, at the place of the value, and with `by_check` (`[TYP-56]`). So the error MAY be a text or data that the program words itself. With `Codec(parse)`, the function belongs to `Decode`. All of this holds for `FromAttribute` (`[PRG-32]`) as well. Plain `Decode` or `Codec` on an opaque type is a compile-time error, and so is a function after `Decode` on any other type. `Encode` needs no function: an opaque type around another passes it on (`[MOD-17]`), and for a record or sum type it is written as for other types.
  ```ml
  pub opaque type Email = String deriving (Eq, Encode, Decode(parse))

  pub fn parse(text: String) -> Email does Fail[EmailError] {
    if text.contains("@") { Email(text) } else { Fail.raise(MissingAt) }
  }
  ```
- **[MOD-18]** Opaque types SHALL NOT implicitly coerce to or from their underlying type across module boundaries.

## 6. Prelude
- **[MOD-19]** A small prelude is imported into every module. It contains exactly:
  - **Types:** the primitive types, `Option`, `Result`, `Ordering`, `List`, `Array`, `Map`, `Set`, and `Range`, with the variants of `Option` and `Result`.
  - **Effects:** `Fail`, and `Console` (`[MOD-20]`).
  - **Traits:** `Eq`, `Ord`, `Debug`, `Display`, `Iter`, and the operator traits `Add`, `Sub`, `Mul`, `Div`, `Rem`, and `Neg`.
  - **Bound for effects:** `NoFail` (`[EFF-45]`).
  - **Functions:** `panic`, `assert`, and `print` and `print_line` of `std/console` (`[PRG-11]`).

  The standard library has a module for each type and its functions, such as `std/list` and `std/option`. So `items.map(f)` works without an import (`[EXP-39]`). Types that are built into the language have one as well, such as `std/i32`, `std/string`, and `std/array`.
- **[MOD-20]** The one system effect in the prelude is `Console` (`[PRG-11]`), because nearly every program writes text. It is still not an ambient global: a function that uses it, also through `print_line`, names it in its effects (`[EFF-06]`), so its signature says what it can do to the outside world, and so do the lists of `[PKG-12]`. No other I/O, clock, randomness, or environment effect SHALL be in the prelude or be an ambient global: a program that reads files or the clock says so with an import at the top.

## 7. Tests
- **[MOD-22]** `test "name" { ... }` declares a test at the top level of any module. Names SHALL be unique within a module. Tests can use private items of their own module and are left out of normal builds.
  ```ml
  test "parse rejects text without @" {
    assert(try parse("anna") == Err(MissingAt))
  }
  ```
  - `asterion test` runs every test of a package, in the order of the modules and of their code, and writes one line for each on the standard output, `ok <module>: <name>`, or `failed <module>: <name>: <why>`, and then how many passed. After the name of a test that took a second or longer, the line says how long, as in `ok cart: many orders (1.4s)`.
  - `asterion test --only <text>` runs only the tests with this text in `<module>: <name>`, so `--only "cart: "` runs those of one module. If there is none, it says so on the standard error.
- **[MOD-23]** A test fails if it panics or if a `Fail` reaches the end of the test unhandled; otherwise it passes. `assert(condition)`, in the prelude, panics when the condition is false. The message of that panic says that an assertion does not hold, and on the next line gives the path of the file in its package, the line of the call, and the call as it is written. If the condition is a comparison with `==`, `!=`, `<`, `<=`, `>`, or `>=` whose operands have a type that implements `Debug`, the message ends with the `Debug` text of the two operands, `left` and `right`, each on its own line. In the code of a test and of a test file (`[MOD-03]`), if one of the two is longer than 50 bytes and they differ, the message shows how instead: both texts are put on lines, with each part of a long value and each line of a long text on a line of its own, `-` stands before a line that only the left value has and `+` before one that only the right value has, marks under two such lines show the part that differs, and `...` stands for lines that are the same and not near a difference. The operands are still evaluated once each, in the order of the code. All effects other than `Fail` SHALL be handled inside the test. The test runner, which is not part of the program, notices the panic and goes on with the next test. A test is over only when the timers that it started through foreign code are over, and a panic in a function that foreign code calls until then is a panic of the test. A test whose timers are not over after 5 seconds fails, and its timers are stopped.
- **[MOD-30]** **Expecting a panic:** `assert_panics(body)` of `std/testing` runs `body`, a function without parameters, and gives the message of the panic that ends it, as a `String`, with the line of its place after it as `[MODE-26]` says. So a test can check what a function does when its caller makes a mistake:
  ```ml
  import std/testing with assert_panics

  test "an index outside of the array stops the program" {
    let items = [1, 2, 3]
    assert(assert_panics { items[9] }.contains("no element at position 9"))
  }
  ```
  - Its type is `fn assert_panics[T, E](body: fn() -> T does E) -> String does E`, so the effects of `body` are those of the call. A `Fail` that `body` raises is not a panic: it goes on to the handler around the call, and `assert_panics` gives nothing.
  - If `body` does not panic, `assert_panics` panics itself, with a message that says so and the place of the call, so the test fails (`[MOD-23]`).
  - A panic ends `body` as it ends a program (`[MODE-26]`): the `defer` expressions that are pending inside `body` do not run, no `handle` or `try` inside `body` sees it, and nothing in `body` can catch it, except another `assert_panics`. Only the call of `assert_panics` stops it, and the code after the call goes on as in any test: values that `body` changed stay changed, and the `defer` expressions and handlers around the call work as always.
  - A panic in a task that `body` starts in a scope inside of `body` ends that scope and is then the panic of `body` (`[EFF-22]`). The same holds under `async.simulate` inside of `body`, and `assert_panics` may also be inside of `async.simulate`. A panic of a task that `body` did not start is not caught by it.
  - Only the code of a test can call `assert_panics`: the body of a `test` (`[MOD-22]`) and the code of a test file (`[MOD-03]`), which are both left out of a program. Anywhere else it is a compile-time error, so a program still cannot catch a panic.
