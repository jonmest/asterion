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
- **[MOD-08]** Imports are qualified by default (`import domain/order` binds `order`); an import MAY give the module another name (`import domain/order as ord`), and MAY bring names with it that are then used without the module (`import domain/order with Order, confirm`), or both (`import domain/order as ord with Order`). An import with names also binds the module's own name, so `order.replay` works after `import domain/order with Order`. A long list of names goes on after `with` or after a `,` at the end of a line. If two imports, or an import and a declaration, give the same name, it is a compile-time error; use an alias.
- **[MOD-31]** **Names that are elsewhere:** If an import or a use names something that is not there, and a module that the file can import has it, the message SHALL name that module and show the whole import to write, together with the names that the file imports from there already: "`Route` is in `std/net/http`: write `import std/net/http with Route`". For a variant, an operation of an effect, and a function of a trait, it is the import of the type, effect, or trait. A name from an import that failed is not reported again where it is used, and neither is a method of a trait that the import would have brought. For a function that is not in the module before the dot, such as `http.sleep`, the message names no operation of an effect elsewhere, because it only has the same name.
- **[MOD-32]** **Other names:** A line such as `/// also: drop, slice_from` in the doc comment of a declaration, a variant, or an operation (`[LEX-05]`) lists what people may call it who know another language or library. Code cannot use these names.
  - If code uses a name that is not there, and the type, effect, or module that should have it has a declaration with this other name, the message SHALL say what it is called: "`drop` is called `skip` here". Names of the prelude are found in this way everywhere, and types, effects, and traits also in the modules that a file can import (`[MOD-31]`).
  - Otherwise, the message suggests a name that differs by a small typing mistake, or else names with the same words, such as `contains` for `contains_key`, or else lists all names if they are few. A declaration that only the standard library can use is not mentioned.
  - For a function that a type does not have, a trait with a function of this name is named if the type could implement it. A type and a trait of the standard library stay as they are, so there the functions of the type come first, and `Zone.find` leads to `Zone.parse` and not to `Iter.find`.
  - `asterion doc` finds a declaration by its other names as well (`[CMD-06]`).
- **[MOD-24]** **Looking up names:** Local variables come first, then the module's own declarations and imports, then the prelude. A local variable therefore hides a module of the same name: after `let order = ...`, `order.total` is a field. If the module has a function that code calls on such a variable, and the type of the variable does not, the message SHALL say that the variable hides the module. Types, effects, and traits share one namespace within a module.
- **[MOD-29]** **No duplicate names:** Names SHALL be unique among the declarations of a module, the fields of a record or variant, the variants of a type, the operations of an effect, the functions of a trait or implementation, the parameters and the type parameters of a declaration, and the variables of a pattern. The alternatives of an or-pattern are separate patterns (`[EXP-13]`).
- **[MOD-09]** Wildcard imports (`import domain/order with *`) are NOT permitted; every unqualified symbol in scope SHALL be explicitly named.

### Passing on
- **[MOD-33]** **An index:** `pub import` passes on declarations of other modules of the package, as if they were declared here for everyone. `pub(pkg) import` passes them on to the package only. A module with such an import is an **index**. Most are the `lib.ast` of a folder (`[MOD-01]`):
  ```ml
  /// YAML, as people write it in settings files.

  /// Reading
  pub import yaml/parser with parse, parse_all

  /// Writing
  pub import yaml/writer with encode_text, to_text
  ```
  Others write `import yaml` and `yaml.parse(text)`, or `import yaml with parse`, and do not have to know the files. For them, `[MOD-31]` and `[MOD-32]` work as if `parse` were declared in `yaml`.
  - Everything with a name of its own can be passed on: types, effects, traits, functions, and top-level values. A type comes with its variants and fields, an effect with its operations and what `deriving (Remote)` wrote for it, and a trait with its functions. An opaque type stays opaque (`[MOD-14]`).
  - The names after `with` are needed. A whole module is not passed on: others import `net/route` by its path, if it has something for them. A name is passed on as it is, and not under another one.
  - The names can also be used in the index itself, but the import gives the module no name there: `import yaml/parser` does, next to it. So `pub import shapes/area with area` is fine, and `as` is an error.
  - A name that is passed on is never unused (`[ARC-21]`). An index can have declarations and other imports of its own, and several imports that pass on names of one module.
- **[MOD-34]** **One place for each name:** A declaration has one module that others import it from. So a module can pass on only what `pub(pkg)` makes visible to it, and each name of a module can be passed on by one index only. A `pub import` of something that is `pub` already is an error, also if it is from another package, and so is a second index for one name. The word before a declaration says who can import it from its own file, and the word before `import` who can import it from the index. If `src/yaml/lib.ast` has the import above, `src/yaml/parser.ast` has:
  ```ml
  pub(pkg) fn parse(text: String) -> Json { read(text) }
  ```
  - An index can pass on what another index passes on with `pub(pkg) import`. The last one is the place of the name.
  - **The same thing everywhere:** What is passed on is the same declaration, wherever it is imported from. Messages, the editor, the documentation (`[CMD-06]`), and the comparison of versions (`[PKG-14]`) name its module as others import it: `yaml.parse`, and never `yaml/parser.parse`. The place of a line in a file, as in a panic (`[MODE-26]`), is still that of its file.
  - Another package can import a module only if it has a declaration that is `pub`, or passes one on with `pub import`, and if it is not a part of an index (`[MOD-40]`). For `import yaml/parser`, the message SHALL show the import of the index that has its names.
  - Inside of the package, a module can import both `yaml` and `yaml/parser`. Messages and the editor offer the index, except to a module that the index itself imports, which would be a circle (`[MOD-05]`).

- **[MOD-40]** **The parts of an index:** A module is a part of an index if the index passes on one of its declarations with `pub import`, directly or through another index, and it has no `pub import` itself. Another package SHALL NOT import a part, also if it has declarations that are `pub`. They are functions of the types that the index passes on, and are found by them (`[EXP-39]`, `[EXP-40]`):
  ```ml
  // src/calendar/day.ast, a part of `calendar`, which has `pub import calendar/day with Day`
  pub(pkg) opaque type Day = i32

  pub fn parse(text: String) -> Option[Day] { usize.parse(text).ok().map(new) }

  pub fn next(day: Day) -> Day { Day(day.number() + 1) }
  ```
  Another package writes `import calendar with Day`, and then `Day.parse(text)` and `day.next()`. So two types of one index can both have a function `parse`, and nobody has to know which file has it.
  - For `import calendar/day with Day`, the message SHALL show `import calendar with Day`. A name in the import that the index does not pass on is left out there, and the message says how it is called.
  - If code calls such a function as one of the index, as in `calendar.next(day)`, the message SHALL say that it is called on a value or on the type.
  - A declaration of a part that is `pub`, but that no other package can reach, because it is no function of a type or effect of this part that the index passes on, and does not stand beside a trait of it that the index passes on (`[TYP-83]`), SHALL have a warning.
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
- **[MOD-41]** **Modules of types:** The functions of a type of the standard library are in the module that declares it, or in a module of their own, whose name is that of the type in small letters, with `_` between words, such as `std/core/option` for `Option`. It is in the folder of the module that declares the type, in the folder that this module itself is, in `std/core`, or directly in `std`; the first one of these that has a function for the type decides. So `items.map(f)` works without an import (`[EXP-39]`). `Char`, `String`, and arrays, which are built into the language, have such a module as well, in `std/core`. The types of numbers have their functions from traits (`[TYP-73]`). Nobody imports the module of a type that every module knows.
- **[MOD-42]** **Modules that moved:** If an import names a module of the standard library that is not there, and there is one with the same last word in another folder, the message SHALL name it and show the whole import, without the names that this module does not have, and say which these are. The same holds for the paths and names that the library had in earlier versions: the message SHALL say where each of them is now, or why it is gone. If the names of one import are in several modules now, it shows an import for each.
  ```text
  error[MOD-08]: there is no module `std/http`
    `Request` is in `std/net/http` now: write `import std/net/http with Request`
  ```
- **[MOD-20]** The one system effect in the prelude is `Console` (`[PRG-11]`), because nearly every program writes text. It is still not an ambient global: a function that uses it, also through `print_line`, names it in its effects (`[EFF-06]`), so its signature says what it can do to the outside world, and so do the lists of `[PKG-12]`. `main` can leave that to its code (`[PRG-78]`). No other I/O, clock, randomness, or environment effect SHALL be in the prelude or be an ambient global: code that reads files or the clock says so with an import at the top.

## 7. Tests
- **[MOD-22]** `test "name" { ... }` declares a test at the top level of any module. Names SHALL be unique within a module. Tests can use private items of their own module and are left out of normal builds.
  ```ml
  test "parse rejects text without @" {
    assert(parse("anna") == Err(MissingAt))
  }
  ```
  - `asterion test` runs every test of a package, in the order of the modules and of their code, and writes one line for each on the standard output, `ok <module>: <name>`, or `failed <module>: <name>: <why>`, and then how many passed. After the name of a test that took a second or longer, the line says how long, as in `ok cart: many orders (1.4s)`.
  - **Tests that do not end:** After 10 seconds, the standard error says which test runs, as in `still running: cart: many orders (10s)`. After 60 seconds, the test fails: its message says so and lists what it does, which is its calls (`[MODE-42]`), and under `async.simulate` what each task does with its calls (`[EFF-43]`). The next tests run as usual. `asterion test --time-limit <seconds>` sets another limit, and the first line comes after a sixth of it. JavaScript cannot stop such a test, so for the target `browser` the message has no calls, and the run ends there.
  - `asterion test --only <text>` runs only the tests with this text in `<module>: <name>`, so `--only "cart: "` runs those of one module. `asterion test src/cart.ast` runs the tests of this file (`[PKG-32]`). If there is no such test, also in no other package of the workspace, the message says so, and the exit code is 1, because a mistyped text would otherwise look like tests that pass.
- **[MOD-23]** A test fails if it panics or if a `Fail` reaches the end of the test unhandled; otherwise it passes. For a `Fail`, the message is `it failed with` and the `Debug` text of the failure, or its `Display` text if the type has no `Debug`, and then the calls that led to the `raise` (`[MODE-42]`). If the type has neither, the message names the type. `assert(condition)`, in the prelude, panics when the condition is false. The message of that panic says that an assertion does not hold, and on the next line gives the path of the file in its package, the line of the call, and the call as it is written. If the condition is a comparison with `==`, `!=`, `<`, `<=`, `>`, or `>=` whose operands have a type that implements `Debug`, the message ends with the `Debug` text of the two operands, `left` and `right`, each on its own line. If the condition joins others with `&&`, each of them is checked on its own in their order, and the message has a line `is false:` with the first one that is false, and what this paragraph says about it alone. In the code of a test and of a test file, a condition that asks a value something, such as `page.shows("tea")` or `!found.is_empty()`, ends the message with that value: its code, or `the value` if that is longer than 40 bytes, and its `Debug` text, if its type implements `Debug`. For the page of `std/web/page/visit`, that is its text. In the code of a test and of a test file (`[MOD-03]`), if one of the two is longer than 50 bytes and they differ, the message shows how instead: both texts are put on lines, with each part of a long value and each line of a long text on a line of its own, `-` stands before a line that only the left value has and `+` before one that only the right value has, marks under two such lines show the part that differs, and `...` stands for lines that are the same and not near a difference. The operands are still evaluated once each, in the order of the code. All effects other than `Fail` SHALL be handled inside the test. If the library has a handler for tests, such as `files.in_memory` for `Files` (`[PRG-13]`), the message about an effect that is not handled names it. The test runner, which is not part of the program, notices the panic and goes on with the next test. A test is over only when the timers that it started through foreign code are over, and a panic in a function that foreign code calls until then is a panic of the test. A test whose timers are not over after 5 seconds fails, and its timers are stopped.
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
  - A panic ends `body` as it ends a program (`[MODE-26]`): the `defer` expressions that are pending inside `body` do not run, no `handle` or `attempt` inside `body` sees it, and nothing in `body` can catch it, except another `assert_panics`. Only the call of `assert_panics` stops it, and the code after the call goes on as in any test: values that `body` changed stay changed, and the `defer` expressions and handlers around the call work as always.
  - A panic in a task that `body` starts in a scope inside of `body` ends that scope and is then the panic of `body` (`[EFF-22]`). The same holds under `async.simulate` inside of `body`, and `assert_panics` may also be inside of `async.simulate`. A panic of a task that `body` did not start is not caught by it.
  - Only the code of a test can call `assert_panics`: the body of a `test` (`[MOD-22]`) and the code of a test file (`[MOD-03]`), which are both left out of a program. Anywhere else it is a compile-time error, so a program still cannot catch a panic.
- **[MOD-25]** **Tests with many inputs:** `forall(property)` of `std/testing` calls a function with 100 inputs that it makes up, or with as many as `forall(inputs: 1000, property: ..)` says. The test fails with the first input for which the function panics or fails:
  ```ml
  import std/testing with forall

  test "reversing twice changes nothing" {
    forall(fn(items: Array[i32]) {
      assert(items.reverse().reverse() == items)
    })
  }
  ```
  - Its type is `fn forall[T: Arbitrary + Debug, X: Display, E](inputs: usize = 100, property: fn(T) -> Unit does (Fail[X], E)) -> Unit does E`. A function with several inputs takes a tuple. For an input that the property says nothing about, the function returns.
  - **The input is made smaller:** After a failure, `forall` looks for a simpler input with which the function also fails: a shorter array, a number nearer to 0, an earlier variant. The test fails with the simplest one that it found, as the `Debug` text of it, which looks like the code that creates it, with the message of its failure, and with the seed:
    ```text
    failed main: reversing changes nothing: the property does not hold for this input:
        [1, 0]
      an assertion does not hold
      main.ast:5: assert(items.reverse() == items)
        left:  [0, 1]
        right: [1, 0]
      seed 0: input 3 failed first, and was made smaller 37 times
      main.ast:3 in test "reversing changes nothing"
    ```
    If the time of the test (`[MOD-22]`) is over before that, the message has the simplest input so far.
  - **The same inputs every time:** The inputs follow from a number, the **seed**, which is 0. So a test gives the same result until the code changes. `asterion test --seed <number>` takes other inputs, and with the seed of a failure the same ones. The first input is always the simplest value of the type.
  - **`Arbitrary`** is the trait of types whose values can be made up. `std/testing` has it for `Unit`, `Bool`, `Char`, `String`, all numbers, `Option`, `Result`, `List`, `Array`, tuples of two to four, `Map`, `Set`, `Duration`, `Time`, `Date`, and `Decimal`. Values at the edges, such as the largest number, `NaN`, an empty text, and characters of several bytes, come more often than others.
  - `deriving (Arbitrary)` writes it for a record and a sum type. The name needs no import. Every type inside needs the trait too, and a type parameter gets it as a bound. An `opaque` type cannot derive it, because values that somebody made up could break what its module promises. It is written by hand, from the values of other types, from `one_of(items)`, which gives one of an array, or from `Choices.choose(most)`, which gives a number from 0 to `most`:
    ```ml
    impl Arbitrary for Email {
      fn arbitrary() -> Email does Choices {
        Email("${Choices.choose(999)}@example.com")
      }
    }
    ```
    An input is made smaller by choosing smaller numbers and fewer of them, and never by changing the value. So what such an implementation promises holds for the small inputs as well, and nothing has to be written for them. The simplest value SHOULD be the one for which every choice is 0.
  - An input that takes more than 2000 choices is given up, so types that contain themselves are fine. If this happens to every input of a test, the test fails and says so.
  - Only the code of a test can call `forall`, as with `assert_panics` (`[MOD-30]`), whose words about a panic hold here as well: pending `defer` expressions of the function do not run, and changes that it made before the panic stay.
