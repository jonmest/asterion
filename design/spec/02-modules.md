# 02 — Modules, Visibility & Opaque Types

## 1. File-to-Module Mapping
- **[MOD-01]** Each `.ast` source file defines exactly one module; the module path is derived from the file path relative to the package source root (e.g., `src/domain/order.ast` maps to `domain/order`). A file `lib.ast` is the module of its folder: `src/yaml/lib.ast` is `yaml`, next to `src/yaml/parser.ast`, which is `yaml/parser`. The same holds in `tests/`. Only `src/lib.ast` itself has the path `lib` inside of its package, and the name of the package outside (`[PKG-05]`). Two files for one module, such as `src/yaml.ast` and `src/yaml/lib.ast`, are an error that names both.
- **[MOD-02]** Nested inline `module { ... }` blocks inside a file are NOT permitted in v1; file boundaries are module boundaries.
- **[MOD-03]** Test files MAY live alongside source files (e.g., `order_test.ast`) or in a dedicated `tests/` directory; test modules MAY import internal (`pub(pkg)`) or public items per `[MOD-10]`. A test file is a module whose name ends in `_test`, or one in the directory `tests/` next to `src/`, whose path starts with `tests/`. A directory `tests/` inside `src/` holds ordinary modules; a package with test files in `tests/` next to `src/` SHALL NOT also have it, because their paths would be the same. Test files are left out of normal builds, and only test files MAY import them. Those of a dependency are not read.

## 2. Acyclic Dependency Graph
- **[MOD-04]** Module imports SHALL form a directed acyclic graph (DAG) across the entire workspace.
- **[MOD-05]** If module `A` transitively imports module `A`, the compiler SHALL reject the build and emit the full cycle path (e.g., `order -> billing -> user -> order`). If one of them is an index (`[MOD-33]`) that another one imports, the message SHALL be at that import, and say which modules to import instead: the parts of a folder import each other, and not their index.
- **[MOD-06]** Mutually recursive types or functions SHALL be defined within the same module.

## 3. Imports & Resolution
- **[MOD-07]** All `import` declarations SHALL appear at the top of the file before any other declarations.
- **[MOD-08]** Imports are qualified by default (`import domain/order` binds `order`); an import MAY give the module another name (`import domain/order as ord`), and MAY bring names with it that are then used without the module (`import domain/order (Order, confirm)`), or both (`import domain/order (Order) as ord`). An import with names also binds the module's own name, so `order.replay` works after `import domain/order (Order)`. The names stand in parentheses, on one line or on several, and there is at least one. If two imports, or an import and a declaration, give the same name, it is a compile-time error; use an alias.
- **[MOD-31]** **Names that are elsewhere:** If an import or a use names something that is not there, and a module that the file can import has it, the message SHALL name that module and show the whole import to write, together with the names that the file imports from there already: "`Route` is in `std/net/http`: write `import std/net/http (Route)`". For a variant, an operation of an effect, and a function of a trait, it is the import of the type, effect, or trait. A name from an import that failed is not reported again where it is used, and neither is a method of a trait that the import would have brought. For a function that is not in the module before the dot, such as `http.sleep`, the message names no operation of an effect elsewhere, because it only has the same name.
- **[MOD-32]** **Other names:** A line such as `/// also: drop, slice_from` in the doc comment of a declaration, a variant, or an operation (`[LEX-05]`) lists what people may call it who know another language or library. Code cannot use these names.
  - If code uses a name that is not there, and the type, effect, or module that should have it has a declaration with this other name, the message SHALL say what it is called: "`drop` is called `skip` here". Names of the prelude are found in this way everywhere, and types, effects, and traits also in the modules that a file can import (`[MOD-31]`).
  - Otherwise, the message suggests a name that differs by a small typing mistake, or else names with the same words, such as `contains` for `contains_key`, or else lists all names if they are few. A declaration that only the standard library can use is not mentioned.
  - For a function that a type does not have, a trait with a function of this name is named if the type could implement it. A type and a trait of the standard library stay as they are, so there the functions of the type come first, and `Zone.find` leads to `Zone.parse` and not to `Iter.find`.
  - `asterion doc` finds a declaration by its other names as well (`[CMD-06]`).
- **[MOD-24]** **Looking up names:** Local variables come first, then the module's own declarations and imports, then the prelude. A local variable therefore hides a module of the same name: after `let order = ...`, `order.total` is a field. If the module has a function that code calls on such a variable, and the type of the variable does not, the message SHALL say that the variable hides the module. Types, effects, and traits share one namespace within a module.
- **[MOD-29]** **No duplicate names:** Names SHALL be unique among the declarations of a module, the fields of a record or variant, the variants of a type, the operations of an effect, the functions of a trait or implementation, the parameters and the type parameters of a declaration, and the variables of a pattern. The alternatives of an or-pattern are separate patterns (`[EXP-13]`).
- **[MOD-09]** Wildcard imports (`import domain/order (*)`) are NOT permitted; every unqualified symbol in scope SHALL be explicitly named.

### Passing on
- **[MOD-33]** **An index:** `pub import` passes on declarations of other modules of the package, as if they were declared here for everyone. `pub(pkg) import` passes them on to the package only. A module with such an import is an **index**. Most are the `lib.ast` of a folder (`[MOD-01]`):
  ```ml
  /// YAML, as people write it in settings files.

  /// Reading
  pub import yaml/parser (parse, parse_all)

  /// Writing
  pub import yaml/writer (encode_text, to_text)
  ```
  Others write `import yaml` and `yaml.parse(text)`, or `import yaml (parse)`, and do not have to know the files. For them, `[MOD-31]` and `[MOD-32]` work as if `parse` were declared in `yaml`.
  - Everything with a name of its own can be passed on: types, effects, traits, functions, and top-level values. A type comes with its variants, its fields, and the functions for it in its file (`[MOD-45]`), an effect with its operations and what `deriving (Remote)` wrote for it, and a trait with its functions. An opaque type stays opaque (`[MOD-14]`).
  - The names in parentheses are needed. A whole module is not passed on: others import `net/route` by its path, if it has something for them. A name is passed on as it is, and not under another one.
  - The names can also be used in the index itself, but the import gives the module no name there: `import yaml/parser` does, next to it. So `pub import shapes/area (area)` is fine, and `as` is an error.
  - A name that is passed on is never unused (`[ARC-21]`). An index can have declarations and other imports of its own, and several imports that pass on names of one module.
- **[MOD-34]** **One place for each name:** A declaration has one module that others import it from. So a module can pass on only what `pub(pkg)` makes visible to it, and each name of a module can be passed on by one index only. A `pub import` of something that is `pub` already is an error, also if it is from another package, and so is a second index for one name. The word before a declaration says who can import it from its own file, and the word before `import` who can import it from the index. If `src/yaml/lib.ast` has the import above, `src/yaml/parser.ast` has:
  ```ml
  pub(pkg) fn parse(text: String) -> Json { read(text) }
  ```
  - An index can pass on what another index passes on with `pub(pkg) import`. The last one is the place of the name.
  - **The same thing everywhere:** What is passed on is the same declaration, wherever it is imported from. Messages, the editor, the documentation (`[CMD-06]`), and the comparison of versions (`[PKG-14]`) name its module as others import it: `yaml.parse`, and never `yaml/parser.parse`. The place of a line in a file, as in a panic (`[MODE-26]`), is still that of its file.
  - Another package can import a module only if it has a declaration that is `pub`, or passes one on with `pub import`, and if it is not a part of an index (`[MOD-40]`). For `import yaml/parser`, the message SHALL show the import of the index that has its names.
  - Inside of the package, a module can import both `yaml` and `yaml/parser`. Messages and the editor offer the index, except to a module that the index itself imports, which would be a circle (`[MOD-05]`).

- **[MOD-45]** **What a module has for a type:** The functions for a type that stand in the file of the type come with it, as its fields do. An index that passes the type on can add functions of other files: it passes them on by name, or declares them. Together they are what the module of the type has for it, and what a dot calls (`[EXP-39]`, `[EXP-40]`). Nothing comes with an effect but its operations: an index passes on a function that uses it by name, as every other one.
  ```ml
  // src/calendar/lib.ast: the module of `Day` and of `Hour`
  pub import calendar/day (Day)

  pub import calendar/hour (Hour, start_of)
  ```
  ```ml
  // src/calendar/day.ast
  pub(pkg) opaque type Day = i32

  pub fn parse(text: String) -> Option[Day] { usize.parse(text).ok().map(new) }

  pub fn next(day: Day) -> Day { Day(day.number() + 1) }
  ```
  With `fn start_of(day: Day) -> Hour` in `calendar/hour`, others write `import calendar (Day)`, and then `Day.parse(text)`, `day.next()`, and `day.start_of()`. So `Day` and `Hour` can both have a function `parse`.
  - It is the same for everybody: a file of the package finds the functions that another package finds, and also those with `pub(pkg)`. The functions of its own file without `pub` are only for that file.
  - An index SHALL NOT have a function for a type under a name that a function in the file of the type has already, unless that one is only for its own file: two that take a value of the type first, or two that give one. For an effect, two that have it.
- **[MOD-40]** **The parts of an index:** A module is a part of an index if the index passes on one of its declarations with `pub import`, directly or through another index, and it has no `pub import` itself. Another package SHALL NOT import a part. What is `pub` in it are the functions that come with the types and effects that the index passes on.
  - For `import calendar/day (Day)`, the message SHALL show `import calendar (Day)`. A name in the import that the index does not pass on is left out there, and the message says how it is called.
  - If code calls such a function as one of the index, as in `calendar.next(day)`, the message SHALL say that it is called on a value or on the type.
  - A declaration of a part that is `pub`, but does not come with a type or effect that the index passes on, SHALL have a warning, because no other package can reach it.
  - A module in the folder of an index that is no part of it, as `net/route` next to `net/lib`, is imported by its own path.
  - The documentation (`[CMD-06]`) shows these functions on the page of the index, with their type.

## 4. Visibility
- **[MOD-10]** All top-level declarations (`fn`, `type`, `trait`, `effect`, `let`) are module-private by default.
- **[MOD-11]** Visibility modifiers:
  - *(none)*: visible only within the declaring module.
  - `pub(pkg)`: visible to all modules within the same package (including package tests), hidden from external packages.
  - `pub`: visible to all modules and external packages.
- **[MOD-12]** A declaration SHALL NOT mention a type, trait, or effect that is less visible than itself. A `pub` function, for example, cannot return a private or `pub(pkg)` type. A declaration that an index passes on is as visible as the index makes it (`[MOD-33]`). So if `yaml` passes on `parse` with `pub import`, it also passes on each type of its package that `parse` takes or gives, and the message says so.

## 5. Opaque Types
- **[MOD-13]** An opaque type is declared with `pub opaque type Name = UnderlyingType` (or `pub(pkg) opaque type ...`).
- **[MOD-14]** Outside the declaring module, an opaque type is nominal: its name is visible, but its constructor, fields, variants, and underlying representation are private and inaccessible.
- **[MOD-15]** An opaque type is a distinct type inside its module too. Only there can its content be reached:
  - If it wraps another type, as in `opaque type Email = String`, its name creates and opens it: `Email(text)`, and `let Email(text) = email`.
  - If it is a record or sum type, its fields and variants can be used as usual.
- **[MOD-16]** At runtime, an opaque type wrapping a single underlying type SHALL have zero representation overhead (erased to the underlying layout).
- **[MOD-17]** An opaque type MAY selectively forward trait implementations from its underlying type via `deriving (Trait1, Trait2)`, provided the underlying type implements those traits. A trait with a function that gives out a `Self` value SHALL NOT be forwarded, because it could create values that skip the module's checks. Such a function returns one, alone or inside another type (e.g., `Add`), fails with one, or calls a function that it was given with one.
  A function with a body in the trait (`[TYP-36]`) that gives out a `Self` value, such as `max` of `Ord`, does not count, and it is not forwarded: the opaque type gets the function of the trait, also if the underlying type has another one. Such a body does not know which type `Self` is. So the only values of it that it can give out are those that it got, or that functions of the required traits give, which the opaque type has to implement by itself.
- **[MOD-21]** **Decoding opaque types:** An opaque type derives `Decode` by naming a validating function from its own module. The function returns `Name`, and its only effect is `Fail[X]`, where `X` implements `Display`. Its one parameter is the wrapped type, or the opaque type itself if that is a record or sum type. If it fails, decoding fails with the `Display` text of that error as the problem, at the place of the value, and with `by_check` (`[PRG-142]`). So the error MAY be a text or data that the program words itself. With `Codec(parse)`, the function belongs to `Decode`. All of this holds as well for `FromColumn` (`[PRG-28]`) of an opaque type around another. Its `shape` is that of the wrapped type, so what an opaque type writes it also reads, as the key of a `Map` too (`[TYP-26]`). Plain `Decode` or `Codec` on an opaque type is a compile-time error, and so is a function after `Decode` on any other type. `Encode` needs no function: an opaque type around another passes it on (`[MOD-17]`), and for a record or sum type it is written as for other types.
  <!-- with
import std/encoding (Decode, Encode)
-->
```ml
  pub opaque type Email = String deriving (Eq, Encode, Decode(parse))

  pub fn parse(text: String) -> Email does Fail[EmailError] {
    if text.contains("@") { Email(text) } else { Fail.raise(MissingAt) }
  }
  ```
- **[MOD-18]** Opaque types SHALL NOT implicitly coerce to or from their underlying type across module boundaries.

## 6. Prelude
- **[MOD-19]** A small prelude is imported into every module. It contains exactly:
  - **Types:** the primitive types, `Option`, `Result`, `Ordering`, `Array`, `Map`, `Set`, `Range`, `NumberError` (`[TYP-53]`), and `ExitCode`, with the variants of `Option` and `Result`.
  - **Effects:** `Fail`, and `Console` (`[MOD-20]`).
  - **Traits:** `Eq`, `Ord`, `Debug`, `Display`, `Iter` (`[TYP-72]`), `Numeric`, `Integer`, `Zero`, and `One` (`[TYP-73]`), `Float` (`[TYP-86]`), `Step` (`[TYP-66]`), and the operator traits `Add`, `Sub`, `Mul`, `Div`, `Rem`, and `Neg`.
  - **Bound for effects:** `NoFail` (`[EFF-45]`).
  - **Functions:** `panic`, `assert`, `attempt`, `exit_code`, `exit_number`, `echo` and `todo` (`[PRG-77]`), and `print` and `print_line` (`[PRG-11]`).

  The prelude declares little itself: it is an index (`[MOD-33]`) that nobody imports, and passes on names of modules of the library. An import of one of its parts is an error that says that no import is needed.
- **[MOD-42]** **Modules that moved:** If an import names a module of the standard library that is not there, and there is one with the same last word in another folder, the message SHALL name it and show the whole import, without the names that this module does not have, and say which these are. The same holds for the paths and names that the library had in earlier versions: the message SHALL say where each of them is now, or why it is gone. If the names of one import are in several modules now, it shows an import for each.
  ```text
  error[MOD-08]: there is no module `std/http`
    `Request` is in `std/net/http` now: write `import std/net/http (Request)`
  ```
- **[MOD-20]** The one system effect in the prelude is `Console` (`[PRG-11]`), because nearly every program writes text. It is still not an ambient global: a function that uses it, also through `print_line`, names it in its effects (`[EFF-06]`), so its signature says what it can do to the outside world, and so do the lists of `[PKG-12]`. `main` can leave that to its code (`[PRG-78]`). No other I/O, clock, randomness, or environment effect SHALL be in the prelude or be an ambient global: code that reads files or the clock says so with an import at the top.

## 7. Tests
- **[MOD-22]** `test "name" { ... }` declares a test at the top level of any module. Names SHALL be unique within a module. Tests can use private items of their own module and are left out of normal builds.
  ```ml
  test "parse rejects text without @" {
    assert(parse("anna") == Err(MissingAt))
  }
  ```
  - `asterion test` runs every test of a package, in the order of the modules and of their code, and writes one line for each on the standard output, `ok <module>: <name>`, or `failed <module>: <name>: <why>`, and then how many passed. After the name of a test that took a second or longer, the line says how long, as in `ok cart: many orders (1.4s)`. What a test that passes has to say (`[MOD-30]`) stands below its line, with two spaces before it.
  - **Tests that do not end:** After 10 seconds, the standard error says which test runs, as in `still running: cart: many orders (10s)`. After 60 seconds, the test fails: its message says so, and what it did last (`[MOD-30]`), such as the case that `every_case` was at, and lists its calls (`[MODE-42]`), and under `async.simulated` what each task does with its calls (`[EFF-43]`). The next tests run as usual. `asterion test --time-limit <seconds>` sets another limit, and the first line comes after a sixth of it. JavaScript cannot stop such a test, so for the target `browser` the message has no calls, and the run ends there.
  - `asterion test --only <text>` runs only the tests with this text in `<module>: <name>`, so `--only "cart: "` runs those of one module. `asterion test src/cart.ast` runs the tests of this file (`[PKG-32]`). If there is no such test, also in no other package of the workspace, the message says so, and the exit code is 1, because a mistyped text would otherwise look like tests that pass.
- **[MOD-23]** A test fails if it panics or if a `Fail` reaches the end of the test unhandled; otherwise it passes. All effects other than `Fail` and `Test` (`[MOD-30]`) SHALL be handled inside the test. If the library has a handler for tests, such as `files.in_memory` for `Files` (`[PRG-13]`), the message about an effect that is not handled names it.
  - **After a `Fail`,** the message is `it failed with` and the `Debug` text of the failure, or its `Display` text if the type has no `Debug`, and then the calls that led to the `raise` (`[MODE-42]`). If the type has neither, the message names the type.
  - **`assert(condition)`,** in the prelude, panics when the condition is false. The message of that panic says that an assertion does not hold, and on the next line gives the path of the file in its package, the line of the call, and the call as it is written.
  - **After a comparison,** the message ends with the two values: if the condition is one with `==`, `!=`, `<`, `<=`, `>`, or `>=` and the type of its operands implements `Debug`, it ends with the `Debug` text of the two operands, `left` and `right`, each on its own line.
  - **Several conditions:** If the condition joins others with `&&`, each of them is checked on its own in their order, and the message has a line `is false:` with the first one that is false, and what this rule says about it alone.
  - **After a question:** In the code of a test and of a test file (`[MOD-03]`), a condition that asks a value something, such as `page.shows("tea")` or `!found.is_empty()`, ends the message with that value: its code, or `the value` if that is longer than 40 bytes, and its `Debug` text, if its type implements `Debug`. For the page of `std/web/page/visit`, that is its text.
  - **Long values:** In the code of a test and of a test file, if one of the two values of a comparison is longer than 50 bytes and they differ, the message shows how instead: both texts are put on lines, with each part of a long value and each line of a long text on a line of its own, `-` stands before a line that only the left value has and `+` before one that only the right value has, marks under two such lines show the part that differs, and `...` stands for lines that are the same and not near a difference.
  - The operands are still evaluated once each, in the order of the code.
  - **After the end:** The test runner, which is not part of the program, notices the panic and goes on with the next test. A test is over only when the timers that it started through foreign code are over, and a panic in a function that foreign code calls until then is a panic of the test. A test whose timers are not over after 5 seconds fails, and its timers are stopped.
- **[MOD-30]** **Expecting a panic:** `assert_panics(body)` of `std/testing` runs `body`, a function without parameters, and gives the message of the panic that ends it, as a `String`, with the line of its place after it as `[MODE-26]` says. So a test can check what a function does when its caller makes a mistake:
  ```ml
  import std/testing (assert_panics)

  test "an index outside of the array stops the program" {
    let items = [1, 2, 3]
    assert(assert_panics { items[9] }.contains("no element at position 9"))
  }
  ```
  - Its type is `fn assert_panics[T, E](body: fn() -> T does E) -> String does Test, E`, so the effects of `body` are those of the call, and `Test`. A `Fail` that `body` raises is not a panic: it goes on to the handler around the call, and `assert_panics` gives nothing.
  - If `body` does not panic, `assert_panics` panics itself, with a message that says so and the place of the call, so the test fails (`[MOD-23]`).
  - A panic ends `body` as it ends a program (`[MODE-26]`): the `defer` expressions that are pending inside `body` do not run, no `handle` or `attempt` inside `body` sees it, and nothing in `body` can catch it, except another `assert_panics`. Only the call of `assert_panics` stops it, and the code after the call goes on as in any test: values that `body` changed stay changed, and the `defer` expressions and handlers around the call work as always.
  - A panic in a task that `body` starts in a scope inside of `body` ends that scope and is then the panic of `body` (`[EFF-22]`). The same holds under `async.simulated` inside of `body`, and `assert_panics` may also be inside of `async.simulated`. A panic of a task that `body` did not start is not caught by it.
  - **`Test`** is the effect of what only a test can do. It has no operations, so nothing can handle it, and it stays visible in the type of every function up to a `test`, which has it. `main` cannot have it, so a program cannot catch a panic. A function for tests says it as any other effect, in a test file, in a module, and in a package: `fn message_of(row: String) -> String does Test`.
  - Every package can write functions for tests as those of `std/testing` are written. `panic_of(body)` gives `Some` with the message of the panic, or `None`. `testing.seed()` gives the number of `--seed` (`[MOD-25]`). `testing.note(text)` says what the test does now, for the message of a test that does not end, and `testing.remark(text)` adds a line below its result (`[MOD-22]`).
- **[MOD-43]** **All combinations:** `every_case { .. }` of `std/testing` runs its block once for every way in which its choices (`[MOD-44]`) can go:
  ```ml
  import std/testing (any, every_case, one_of)

  test "nobody writes to a retired app" {
    every_case {
      let role = one_of([Owner, Editor, Guest])
      let is_retired: Bool = any()
      assert(may_write(role, is_retired) == (role != Guest && !is_retired))
    }
  }
  ```
  - The first case takes the first value of each choice. The next one takes the next value of the last choice that has another one, and all choices after it begin anew. So the last choice changes first, as the inner one of two loops. Which choices there are MAY depend on the ones before. There are no random numbers, and the first case that fails ends the test.
  - **Not too many:** `every_case(most: 100000) { .. }` sets how many cases there may be, 10,000 if nothing is said. As soon as it is certain that there are more, the test fails, and the message says how many there are at least: those that ran, and one for each value that a choice of the last one has left.
  - The same choices SHALL lead to the same next choice. If they do not, because the block uses something outside of it that changed, the test fails and says so: otherwise some cases would be left out.
- **[MOD-25]** **Cases by chance:** `random_cases(1000) { .. }` of `std/testing` runs its block with choices (`[MOD-44]`) by chance until 1000 cases counted. The number is always written:
  ```ml
  import std/testing (any, random_cases)

  test "reversing twice changes nothing" {
    random_cases(100) {
      let items: Array[i32] = any()
      assert(items.reverse().reverse() == items)
    }
  }
  ```
  - **A simple case:** After a failure, `random_cases` looks for a simpler case that fails too, also in another way: a shorter array, a number nearer to 0, an earlier variant. It makes the numbers behind the choices fewer and smaller, and never changes a value itself, so what a helper or an `Arbitrary` promises about its values holds for the simple ones as well. It stops after 5000 tries, or as many as `most_tries:` says, where a case counts once more for each thousand of its choices, and the message says so if that ended the search. If the time of the test (`[MOD-22]`) is over before, the message has the simplest case so far.
  - **The same cases every time:** They follow from a number, the **seed**, which is 0. So a test gives the same result until the code changes. `asterion test --seed <number>` takes other cases, and with the seed of a failure the same ones. In the first case, each choice is the first or simplest value.
  - A case that chooses more than 100,000 numbers, or as many as `most_choices:` says, is a failure, because its values may have no end. Types that contain themselves come to an end: the further a case goes, the more often a choice between few things takes the first one. An element of `array_of` begins anew, so a large array has elements as varied as a small one.
- **[MOD-44]** **Choices of a test:** In the blocks of `every_case` and `random_cases`, and in functions with `does Choices`, these functions of `std/testing` choose:

  | Function | What it gives |
  |---|---|
  | `one_of(items)` | One of an array or of a range of whole numbers: `one_of([1, 5])`, `one_of(0..=100)`. The simplest one comes first. The trait `Choosable` says what else it can take |
  | `any()` | A value of a type with `Arbitrary`, which its place says: `let events: Array[Event] = any()` |
  | `array_of(lengths) { .. }` | An array of what the block gives, whose length is one of `lengths`: `array_of(0..=3) { any() }`, `array_of([0, 1, 5000]) { one_of(kinds) }` |
  | `assume(condition)` | Nothing. If the condition is false, the case ends here and does not count |

  - **A failure** shows the values in the order in which they were chosen, each on a line of its own as its `Debug` text, or the beginning of it if it is longer than 2000 characters, then the message of the failure, which is that of any test (`[MOD-23]`), and then how to run only this case. Of values inside of others it shows only the outer one. The values of a helper that uses `one_of` itself are those that it chose. For a `Fail`, of which the block can have up to four, the message is `it failed with` and its `Display` text:
    ```text
    failed main: reversing changes nothing: a case of `random_cases` fails with these values:
        [1, 0]
      an assertion does not hold
      main.ast:6: assert(items.reverse() == items)
        left:  [0, 1]
        right: [1, 0]
      seed 0: case 3 failed first, and was made simpler 37 times
      only this case: random_cases(100, only: [1, 1, 0, 1, 0, 0, 0]) { .. }
      main.ast:4 in test "reversing changes nothing"
    ```
  - **Only one case:** `only:`, which both functions have, runs the one case with these numbers. A case with more than 200 choices has no such line: the same test comes to it again. It never passes: if the case holds by now, the test fails and says that `only` hides all others.
  - **Cases that do not count:** `random_cases` tries others in their place, at most ten times as many as it was asked for. If less than were asked for counted, or less than a tenth of those of `every_case`, a line below the result of the test says how many (`[MOD-22]`). If none counted, the test fails.
  - **State outside of the block** is not reset. A variable, a handler, and a database around the block keep what earlier cases did to them. What has to be new for each case is made inside of the block, as with `with sqlite.in_memory` or `with async.simulated`. The block has all effects of the code around it, and handlers MAY be around it and inside of it.
  - **`Arbitrary`** is the trait of types whose values can be made up. `std/testing` has it for `Unit`, `Bool`, `Char`, `String`, all numbers, `Option`, `Result`, `List`, `Array`, tuples of two to four, `Map`, `Set`, `SortedMap`, `SortedSet`, `Duration`, `Time`, `Date`, and `Decimal`. By chance, values at the edges, such as the largest number, `NaN`, an empty text, and characters of several bytes, come more often than others. In `every_case`, a type with too many values for it makes the test fail, as said above.
  - `deriving (Arbitrary)` writes it for a record and a sum type. Every type inside needs the trait too, and a type parameter gets it as a bound. An `opaque` type cannot derive it, because values that somebody made up could break what its module promises. It is written by hand with the functions above:
    ```ml
    impl Arbitrary for Email {
      fn arbitrary() -> Email does Choices {
        Email("${one_of(0..1000)}@example.com")
      }
    }
    ```
  - `Choices` is an effect like any other, and its operations are public: a program or a package MAY handle it to try cases in another way.
