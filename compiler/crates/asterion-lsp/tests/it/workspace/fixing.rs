//! A message carries the change that repairs the code. Each test makes the change, and compiles the
//! result: the message is gone, and mostly there is no other.

use serde_json::Value;

use crate::workspace::world::{World, member};

/// The entries that the editor shows at the marked place.
fn offered(world: &World) -> Vec<Value> {
    let answer = world.ask("textDocument/codeAction", &world.place());
    answer["result"].as_array().unwrap().clone()
}

fn titles(world: &World) -> Vec<String> {
    let titles = offered(world)
        .into_iter()
        .map(|action| action["title"].as_str().unwrap().to_owned());
    titles.collect()
}

/// All files after the entry called `title` was chosen.
fn chosen(world: &World, title: &str) -> World {
    let actions = offered(world);
    let action = actions.iter().find(|action| action["title"] == title);
    let action = action.unwrap_or_else(|| panic!("no `{title}` in {:?}", titles(world)));
    world.with(&action["edit"])
}

/// The file after the entry was chosen. It has no error and no warning, apart from those about code
/// that still has to be written, and it is in the form of the formatter.
fn fixed(text: &str, title: &str) -> String {
    let changed = chosen(&World::file(text), title);
    let mut problems = changed.problems();
    let main = changed.module("shop", "main").to_owned();
    if main.contains("todo()") {
        let is_open = |problem: &String| {
            problem.contains("still has to be written") || problem.contains("is never used")
        };
        problems.retain(|problem| !is_open(problem));
    }
    assert!(problems.is_empty(), "{main}\n{problems:#?}");
    assert_eq!(asterion_fmt::format(&main).as_ref(), Ok(&main), "{main}");
    main
}

// [PKG-24], [EFF-06]
#[test]
fn an_effect_is_added_to_the_type_of_the_function() {
    let title = "Add `Console` to the effects of `hello`";
    let none = fixed("pub fn hello() -> Unit { ^print_line(\"a\") }\n", title);
    assert!(none.starts_with("pub fn hello() -> Unit does Console {"));
    let empty = "pub fn hello() -> Unit does () { ^print_line(\"a\") }\n";
    assert!(fixed(empty, title).starts_with("pub fn hello() -> Unit does Console {"));
    // The effect needs an import, and joins the others.
    let clock = "import std/async (Async)\nimport std/time\n\n\
                 fn later() -> time.Time does time.Clock { time.Clock.now() }\n\n\
                 pub fn hello() -> time.Time does Async {\n  Async.sleep(time.Duration.seconds(1))\n  ^later()\n}\n";
    let main = fixed(clock, "Add `Clock` to the effects of `hello`");
    assert!(main.contains("import std/time (Clock)\n"), "{main}");
    assert!(main.contains("-> time.Time does Async, Clock {"), "{main}");
}

// [PKG-24], [EFF-06], [EFF-08]
#[test]
fn an_effect_is_added_before_the_parameter_for_all_others() {
    let title = "Add `Console` to the effects of `twice`";
    let text = "pub fn twice[E](body: fn() -> Unit does E) -> Unit does E {\n  ^print_line(\"a\")\n  body()\n}\n";
    assert!(fixed(text, title).contains("-> Unit does Console, E {"));
    let several = text.replace("-> Unit does E {", "-> Unit does Fail[String], E {");
    let main = fixed(&several, title);
    assert!(main.contains("does Fail[String], Console, E {"), "{main}");
}

// [PKG-24], [EXP-45]
#[test]
fn an_effect_whose_error_is_not_known_is_not_written() {
    let text = "pub fn f() -> i32 {\n  ^Err(1).map_err(fn(_) todo())\n  1\n}\n";
    let titles = titles(&World::file(text));
    assert!(
        titles.iter().all(|title| !title.contains("Fail[_]")),
        "{titles:?}"
    );
}

// [PKG-24], [EFF-19], [EXP-45]
#[test]
fn a_question_mark_is_written_after_a_call() {
    let title = "Write `?` after it to pass the failure on";
    let read = "fn read(text: String) -> String does Fail[String] {
  if text == \"\" { Fail.raise(\"nothing\") } else { text }
}
";
    let used = format!(
        "pub fn both(text: String) -> String does Fail[String] {{\n  \"${{^read(text)}}!\"\n}}\n\n{read}"
    );
    assert!(fixed(&used, title).contains("\"${read(text)?}!\""));
    let method = format!(
        "pub fn next(text: String) -> usize does Fail[String] {{\n  ^read(text).byte_len()\n}}\n\n{read}"
    );
    assert!(fixed(&method, title).contains("  read(text)?.byte_len()\n"));
    // The type of the function gets what it does not say yet.
    let unsaid =
        format!("pub fn next(text: String) -> usize {{\n  ^read(text).byte_len()\n}}\n\n{read}");
    let title = "Write `?` after it to pass the failure on, and write `does Fail[String]` after the \
                 type of the result of `next`";
    assert!(
        fixed(&unsaid, title).contains("-> usize does Fail[String] {\n  read(text)?.byte_len()\n}")
    );
}

// [PKG-24], [EXP-45]
#[test]
fn a_failure_that_does_not_matter_is_ignored() {
    let lost = "pub fn check(text: String) -> Bool {\n  ^i32.parse(text)\n  true\n}\n";
    let title = "Write `let _ =` before it if a failure does not matter here";
    assert!(fixed(lost, title).contains("  let _ = i32.parse(text)\n"));
}

const SHAPES: &str = "\
pub type Shape =
  | Square { side: f64 }
  | Circle(f64)
  | Point

";

// [PKG-24], [EXP-15]
#[test]
fn arms_that_are_missing_are_added() {
    let some = format!(
        "{SHAPES}pub fn area(shape: Shape) -> f64 {{\n  ^match shape {{\n    Point => 0.0\n  }}\n}}\n"
    );
    let main = fixed(&some, "Add the missing arms");
    let arms = "  match shape {\n    Point => 0.0\n    Square { side } => todo()\n    Circle(_) => todo()\n  }\n";
    assert!(main.contains(arms), "{main}");
    let short = "pub fn has(value: Option[i32]) -> Bool {\n  ^match value { Some(_) => true }\n}\n";
    let main = fixed(short, "Add an arm for `None`");
    let arms = "    Some(_) => true\n    None => todo()\n";
    assert!(main.contains(arms), "{main}");
    let numbers = "pub fn is_one(value: i32) -> Bool {\n  ^match value { 1 => true }\n}\n";
    assert!(fixed(numbers, "Add an arm for the rest").contains("    _ => todo()\n"));
    // A message names three of them, and all are added.
    let days =
        "pub type Day = A | B | C | D | E\n\npub fn next(day: Day) -> Day {\n  ^match day {}\n}\n";
    assert_eq!(
        fixed(days, "Add the missing arms")
            .matches("todo()")
            .count(),
        5
    );
}

// [PKG-24], [EFF-39]
#[test]
fn clauses_that_are_missing_are_added() {
    let text = "\
pub effect Board {
  fn add(title: String, count: i32) -> i32
  fn close(id: i32) -> Unit
  fn count() -> i32
}

pub fn run(body: fn() -> i32 does Board) -> i32 {
  ^handle body() {
    Board.count() => 1
  }
}
";
    let changed = chosen(&World::file(text), "Add the missing clauses");
    let main = changed.module("shop", "main");
    let clauses = "    Board.count() => 1\n    Board.add(title, count) => todo()\n    Board.close(id) => todo()\n  }\n";
    assert!(main.contains(clauses), "{main}");
    let problems = changed.problems();
    assert!(
        !problems.iter().any(|problem| problem.contains("no clause")),
        "{problems:#?}"
    );
}

// [PKG-24], [TYP-06]
#[test]
fn fields_that_are_missing_are_added() {
    let user = "pub type User = { name: String, age: i32, is_new: Bool }\n\n";
    let short = format!("{user}pub fn ada() -> User {{ ^User {{ name: \"Ada\" }} }}\n");
    let main = fixed(&short, "Add the missing fields");
    assert!(
        main.contains("User { name: \"Ada\", age: todo(), is_new: todo() }"),
        "{main}"
    );
    let empty = format!("{user}pub fn ada() -> User {{ ^User {{}} }}\n");
    assert!(fixed(&empty, "Add the missing fields").contains("User { name: todo(), age: todo()"));
    let long = format!(
        "{user}pub fn ada() -> User {{\n  ^User {{\n    name: \"Ada\", // her name\n    age: 36,\n  }}\n}}\n"
    );
    let main = fixed(&long, "Add the field `is_new`");
    assert!(
        main.contains("    age: 36,\n    is_new: todo(),\n  }"),
        "{main}"
    );
}

// [PKG-24], [MOD-08], [EXP-23]
#[test]
fn an_import_and_a_changed_record_with_the_word_with_are_rewritten() {
    let import = fixed(
        "import std/time ^with Clock,\n  Time\n\npub fn f() -> Time does Clock { Clock.now() }\n",
        "Write the names in parentheses",
    );
    assert!(
        import.starts_with("import std/time (Clock, Time)\n\npub fn f"),
        "{import}"
    );
    let update = fixed(
        "pub type A = { b: i32 }\n\npub fn f(a: A) -> A { { a ^with b: 1 } }\n",
        "Write the record with `..` before it",
    );
    assert!(update.ends_with("-> A { { ..a, b: 1 } }\n"), "{update}");
}

// [PKG-24], [TYP-06]
#[test]
fn a_misspelled_field_is_corrected() {
    let user = "pub type User = { name: String }\n\n";
    let title = "Change it to `name`";
    let read = format!("{user}pub fn show(user: User) -> String {{ user.^nme }}\n");
    assert!(fixed(&read, title).contains("{ user.name }"));
    let made = format!("{user}pub fn ada() -> User {{ User {{ ^nme: \"Ada\" }} }}\n");
    assert!(fixed(&made, title).contains("User { name: \"Ada\" }"));
    // Here, the name is that of a value as well, which stays.
    let short = format!("{user}pub fn of(nme: String) -> User {{ User {{ ^nme }} }}\n");
    assert!(fixed(&short, title).contains("User { name: nme }"));
    let taken =
        format!("{user}pub fn show(user: User) -> String {{\n  let {{ ^nme }} = user\n  nme\n}}\n");
    let taken = fixed(&taken, title);
    assert!(taken.contains("let { name: nme } = user"), "{taken}");
}

// [PKG-24], [MOD-31]
#[test]
fn a_call_of_an_operation_gets_its_effect_and_the_import() {
    // The type of the function still has to say the effect, which is a message of its own.
    let world = World::file("pub fn f() -> Unit { let _ = ^zone() }\n");
    let changed = chosen(&world, "Import `Clock` from `std/time`");
    let main = changed.module("shop", "main");
    assert!(main.contains("import std/time (Clock)\n"), "{main}");
    assert!(main.contains("let _ = Clock.zone()"), "{main}");
}

// [PKG-24], [EXP-40]
#[test]
fn a_function_is_called_after_its_module_and_an_operation_after_its_effect() {
    let effect = "import std/system/files (Files)\n\n\
                  pub fn f() -> Bool does Files { ^Files.read_text(\"a\").is_ok() }\n";
    let main = fixed(effect, "Write `files.read_text(...)`");
    assert!(
        main.contains("{ files.read_text(\"a\").is_ok() }"),
        "{main}"
    );
    let printing = "pub fn f() -> Unit does Console { ^Console.print_error(\"a\") }\n";
    let main = fixed(printing, "Import `std/system/console`");
    assert!(main.starts_with("import std/system/console\n"), "{main}");
    let known = "pub fn f() -> Unit does Console { ^Console.print_line(\"a\") }\n";
    let main = fixed(known, "Write `print_line(...)`");
    assert!(main.contains("{ print_line(\"a\") }"), "{main}");
    let module = "import std/async (Async)\nimport std/time (Duration)\n\n\
                  pub fn f() -> Unit does Async { async.^sleep(Duration.seconds(1)) }\n";
    let main = fixed(
        module,
        "`sleep` is an operation of the effect `Async`: write `Async.sleep(...)`",
    );
    assert!(
        main.contains("{ Async.sleep(Duration.seconds(1)) }"),
        "{main}"
    );
}

// [PKG-24], [MOD-24], [MOD-32], [TYP-40]
#[test]
fn a_name_that_is_not_there_becomes_the_right_one() {
    for (text, title, wanted) in [
        (
            "pub fn f() -> i32 {\n  let count = 1\n  let _ = count\n  ^cont\n}\n",
            "Change it to `count`",
            "  count\n}",
        ),
        (
            "pub fn f(a: ^Sting) -> String { a }\n",
            "Change it to `String`",
            "a: String",
        ),
        (
            "pub fn f(a: Array[i32]) -> Array[i32] { a.^drop(1) }\n",
            "Change it to `skip`",
            "{ a.skip(1) }",
        ),
        (
            "pub fn f(a: Array[i32]) -> ^Boolean { a.is_empty() }\n",
            "Change it to `Bool`",
            "-> Bool {",
        ),
        (
            "pub type A = One | Two\n\npub type B = One | Three\n\npub fn f() -> Unit { let _ = ^One }\n",
            "Change it to `B.One`",
            "let _ = B.One",
        ),
        (
            "pub effect Log {\n  fn write(text: String) -> Unit\n}\n\npub fn f() -> Unit does Log { Log.^writ(\"a\") }\n",
            "Change it to `write`",
            "{ Log.write(\"a\") }",
        ),
    ] {
        let main = fixed(text, title);
        assert!(main.contains(wanted), "{main}");
    }
}

// [PKG-24], [LEX-08], [LEX-15], [GRM-21]
#[test]
fn what_other_languages_write_is_changed() {
    let types = "pub fn f(n: ^int) -> i32 { n }\n";
    assert!(fixed(types, "Change it to `i32`").contains("n: i32"));
    let text = "pub fn f() -> String { ^'abc' }\n";
    assert!(fixed(text, "Write it as text: `\"abc\"`").contains("{ \"abc\" }"));
    let chain = "pub fn f(n: i32) -> i32 {\n  if n > 2 { 1 } ^elif n > 1 { 2 } else { 3 }\n}\n";
    assert!(fixed(chain, "Change it to `else if`").contains("else if n > 1 { 2 }"));
}

// [PKG-24], [TYP-20]
#[test]
fn a_type_that_a_log_or_echo_needs_to_show_gets_deriving() {
    let text = "pub type Point = { x: i32 }\n\npub fn f(point: Point) -> Point { ^echo(point) }\n";
    // What is left is the warning about every `echo`.
    let changed = chosen(&World::file(text), "Add `deriving (Debug)` to `Point`");
    let wanted = text.replace("{ x: i32 }", "{ x: i32 } deriving (Debug)");
    assert_eq!(changed.module("shop", "main"), wanted.replace('^', ""));
    assert_eq!(changed.problems().len(), 1);
}

// [PKG-24], [GRM-10], [GRM-21]
#[test]
fn an_operator_or_word_of_another_language_is_changed() {
    for (statement, title, wanted) in [
        (
            "^var n = 1\n  n += 1",
            "Change it to `let mut`",
            "let mut n = 1",
        ),
        ("^const n = 1", "Change it to `let`", "let n = 1"),
        ("let mut n = 1\n  n^++", "Change it to `n += 1`", "n += 1\n"),
        ("let n = 1 ^=== 1", "Change it to `==`", "let n = 1 == 1"),
        (
            "let n = true ^and false",
            "Change it to `&&`",
            "let n = true && false",
        ),
        (
            "let n = if 1 ^= 1 { 2 } else { 3 }",
            "Change it to `==`",
            "if 1 == 1 {",
        ),
    ] {
        let text = format!("pub fn f() -> Unit {{\n  {statement}\n  let _ = n\n}}\n");
        let main = fixed(&text, title);
        assert!(main.contains(wanted), "{main}");
    }
}

// [PKG-24], [MOD-10]
#[test]
fn a_private_name_becomes_one_of_the_package() {
    let main = "import user\n\npub fn f() -> i32 { user.^age() }\n";
    let user = "/// How old.\nfn age() -> i32 { 1 }\n";
    let world = World::new(&[member("shop", &[], &[("main", main), ("user", user)])]);
    let changed = chosen(&world, "Write `pub(pkg)` before `age` where it is declared");
    changed.is_right();
    let wanted = "/// How old.\npub(pkg) fn age() -> i32 { 1 }\n";
    assert_eq!(changed.module("shop", "user"), wanted);
}

// [PKG-24], [ARC-21]
#[test]
fn what_is_not_used_is_removed_or_says_so() {
    let imports = "import std/core/list\nimport std/encoding\nimport std/time (^Clock, Time)\n\n\
                   pub fn at(time: Time) -> Time { time }\n\npub fn none() -> usize { list.len([1]) }\n";
    let one = chosen(&World::file(imports), "Remove `Clock` from the imports");
    assert!(
        one.module("shop", "main")
            .starts_with("import std/core/list\nimport std/encoding\nimport std/time (Time)\n")
    );
    let all = fixed(imports, "Remove all unused imports");
    assert!(
        all.starts_with("import std/core/list\nimport std/time (Time)\n\n"),
        "{all}"
    );
    let title = "Say with `_` that it is not used";
    let variable = "pub fn one() -> i32 {\n  let ^two = 2\n  1\n}\n";
    assert!(fixed(variable, title).contains("let _two = 2"));
    let field = "pub type User = { name: String }\n\npub fn one(user: User) -> i32 {\n  let User { ^name } = user\n  1\n}\n";
    assert!(fixed(field, title).contains("User { name: _name }"));
}

// [PKG-24], [TYP-15], [TYP-17]
#[test]
fn a_value_gets_the_type_that_is_needed() {
    for (body, title, wanted) in [
        (
            "fn f(n: i32) -> String { ^n }",
            "Show it as text",
            "{ n.display() }",
        ),
        (
            "fn f(n: i32) -> String { ^n + 1 }",
            "Show it as text",
            "{ (n + 1).display() }",
        ),
        (
            "fn f(n: Array[i32]) -> String { ^n }",
            "Show it as text for developers",
            "{ n.debug() }",
        ),
        (
            "fn f() -> String { ^'a' }",
            "Write it as text: `\"a\"`",
            "{ \"a\" }",
        ),
        (
            "fn f(n: i32) -> i64 { ^n }",
            "Write `.to_i64()` after it",
            "{ n.to_i64() }",
        ),
        (
            "fn f(n: i32) -> Option[i32] { ^n }",
            "Write `Some(...)` around it",
            "{ Some(n) }",
        ),
        (
            "fn f(n: i32) -> Result[i32, String] { ^n }",
            "Write `Ok(...)` around it",
            "{ Ok(n) }",
        ),
        (
            "fn f(n: fn() -> i32) -> i32 { ^n }",
            "Call the function",
            "{ n() }",
        ),
        (
            "fn f(n: Result[i32, String]) -> i32 does Fail[String] { ^n }",
            "Write `?` after it",
            "{ n? }",
        ),
    ] {
        let main = fixed(&format!("pub {body}\n"), title);
        assert!(main.contains(wanted), "{main}");
    }
}

// [PKG-24], [TYP-20], [TYP-23]
#[test]
fn traits_that_are_missing_are_asked_for_or_derived() {
    let bound = "pub fn largest[T](a: T, b: T) -> T { if ^a > b { a } else { b } }\n";
    assert!(fixed(bound, "Ask for `T: Ord`").contains("fn largest[T: Ord](a: T, b: T)"));
    let second =
        "pub fn show[T: Eq](a: T, b: T) -> String {\n  if a == b { \"\" } else { \"${^a}\" }\n}\n";
    assert!(fixed(second, "Ask for `T: Display`").contains("[T: Eq + Display]"));
    // The type is in another module of the package.
    let main = "import user (User)\n\npub fn is_same(a: User, b: User) -> Bool { ^a == b }\n";
    for (declared, wanted) in [
        (
            "pub type User = { name: String }\n",
            "{ name: String } deriving (Eq)\n",
        ),
        (
            "pub type User = { name: String } deriving (Debug)\n",
            "{ name: String } deriving (Debug, Eq)\n",
        ),
    ] {
        let files = [("main", main), ("user", declared)];
        let world = World::new(&[member("shop", &[], &files)]);
        let changed = chosen(&world, "Add `deriving (Eq)` to `User`");
        changed.is_right();
        assert!(changed.module("shop", "user").contains(wanted));
    }
}

// [PKG-24], [TYP-24]
#[test]
fn a_trait_to_derive_comes_with_its_import() {
    let missing = "pub type User = { name: String } deriving (Eq, ^Codec)\n";
    let title = "Import `Codec` from `std/encoding`";
    assert!(fixed(missing, title).starts_with("import std/encoding (Codec)\n"));
    let code = "import std/encoding (Value)\n\npub type User = { name: String }\n\n\
                pub fn written(user: User) -> Value { ^user.encode() }\n";
    let main = fixed(code, "Add `deriving (Encode)` to `User`");
    assert!(
        main.contains("import std/encoding (Encode, Value)\n"),
        "{main}"
    );
    assert!(
        main.contains("{ name: String } deriving (Encode)\n"),
        "{main}"
    );
}

// [PKG-24], [MOD-17]
#[test]
fn an_opaque_type_passes_on_what_is_missing() {
    let start = "pub opaque type Id = i32\n\n";
    for (code, derived) in [
        ("pub fn f(a: Id, b: Id) -> Bool { ^a == b }\n", "Eq"),
        ("pub fn f(a: Id) -> String { \"${^a}\" }\n", "Display"),
        ("pub fn f(a: Id) -> String { ^a.debug() }\n", "Debug"),
    ] {
        let title = format!("Add `deriving ({derived})` to `Id`");
        let main = fixed(&format!("{start}{code}"), &title);
        let wanted = format!("pub opaque type Id = i32 deriving ({derived})\n");
        assert!(main.contains(&wanted), "{main}");
    }
}

// [PKG-24], [EXP-07], [EXP-45], [TYP-16]
#[test]
fn small_words_that_are_missing_are_written() {
    let mutable = "pub fn two() -> i32 {\n  let one = 1\n  ^one = 2\n  one\n}\n";
    assert!(fixed(mutable, "Declare `one` with `mut`").contains("let mut one = 1"));
    let ignored = "pub fn two() -> i32 {\n  ^[1].len()\n  2\n}\n";
    assert!(fixed(ignored, "Ignore it with `let _ = `").contains("  let _ = [1].len()\n"));
    let array =
        "pub fn two() -> Array[i32] {\n  let mut items = [1]\n  ^items.push(2)\n  items\n}\n";
    let main = fixed(array, "Give the new array to `items`");
    assert!(main.contains("  items = items.push(2)\n"), "{main}");
    let without = "pub fn two(n: i32) -> i32 { ^if n > 1 { 2 } }\n";
    assert!(fixed(without, "Add an `else`").contains("{ 2 } else { todo() }"));
    let result = "pub fn name^() { \"Ada\" }\n";
    assert!(fixed(result, "Write `-> String`").contains("fn name() -> String {"));
    let large = "pub let ^limit = 3000000000\n";
    assert!(fixed(large, "Write `i64`").contains("let limit: i64 = 3000000000"));
}

// [PKG-24], [MOD-31]
#[test]
fn an_import_has_a_short_name_in_the_menu() {
    let world = World::file("pub fn f(a: ^Duration) -> Unit { let _ = a }\n");
    assert_eq!(
        titles(&world),
        [
            "Import `Duration` from `std/time`",
            "Import `Duration` from `std/encoding/proto/well_known`"
        ]
    );
    // The person has to choose between two, so neither is the one that an editor makes at once.
    assert_eq!(offered(&world)[0]["isPreferred"], false);
    let world = World::file("pub fn f(a: ^Decimal) -> Unit { let _ = a }\n");
    assert_eq!(titles(&world), ["Import `Decimal` from `std/core/decimal`"]);
    assert_eq!(offered(&world)[0]["isPreferred"], true);
    let module = World::file("pub fn f() -> Unit { let _ = ^observed.logged() }\n");
    assert_eq!(
        titles(&module),
        [
            "Import `std/cloud/storage/observed`",
            "Import `std/database/observed`",
            "Import `std/net/grpc/observed`",
            "Import `std/net/http/observed`"
        ]
    );
}

// [PKG-24], [EFF-14]
#[test]
fn a_resume_at_the_end_of_a_clause_becomes_the_value() {
    let code = |clause: &str| {
        format!(
            "pub effect Stock {{\n  fn take(item: String) -> i32 does Fail[String]\n}}\n\n\
             fn found(item: String) -> Result[i32, String] {{ Ok(item.byte_len().to_i32()) }}\n\n\
             pub fn stock[T, E](body: fn() -> T does (Stock, E)) -> T does E {{\n  \
               handle body() {{\n    Stock.take(item) => {clause}\n  }}\n}}\n"
        )
    };
    for (before, after) in [
        (
            "^resume(Ok(item.byte_len().to_i32()))",
            "item.byte_len().to_i32()",
        ),
        ("^resume(found(item))", "found(item)?"),
        (
            "if item == \"\" { ^resume(Err(\"empty\")) } else { resume(found(item)) }",
            "if item == \"\" { Fail.raise(\"empty\") } else { resume(found(item)) }",
        ),
    ] {
        let changed = chosen(&World::file(&code(before)), "Write the value alone");
        let main = changed.module("shop", "main");
        assert!(
            main.contains(&format!("Stock.take(item) => {after}\n")),
            "{main}"
        );
        let left = changed.problems();
        let is_left = left
            .iter()
            .any(|problem| problem.contains("nothing comes after"));
        assert_eq!(is_left, after.contains("resume"), "{left:?}");
    }
}
