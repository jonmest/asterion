//! What the messages say about a name that is not there (MOD-32).

use asterion_compile::Compilation;
use asterion_diag::Diagnostic;

use crate::program;

/// Everything that the messages say.
fn said(compilation: &Compilation) -> String {
    let texts = compilation
        .diagnostics
        .iter()
        .map(|diagnostic: &Diagnostic| {
            let report = diagnostic.report();
            let hints = report.hints().iter().map(|hint| &hint.message);
            let labels = report.labels().iter().map(|label| &label.message);
            let more = report.notes().iter().chain(hints).chain(labels);
            let more: Vec<_> = more.map(String::as_str).collect();
            format!("{}: {}", report.message(), more.join("; "))
        });
    texts.collect::<Vec<_>>().join("\n")
}

/// Compiles each code, which has one mistake, and compares what is said.
fn compare(cases: &[(&str, &str)]) {
    for (code, wanted) in cases {
        assert_eq!(said(&program::compile(code)), *wanted, "{code}");
    }
}

// [MOD-32]
#[test]
fn a_function_with_another_name_in_other_languages_is_named() {
    compare(&[
        (
            "fn f() -> Array[i32] { [1, 5, 3].drop(1) }",
            "`Array[i32]` has no function `drop`: `drop` is called `skip` here, as \
             in `value.skip(count)`",
        ),
        (
            "fn f(ages: Map[String, i32]) -> Bool { ages.contains_key(\"a\") }",
            "`Map` has no function `contains_key`: `contains_key` is called \
             `contains` here, as in `value.contains(key)`",
        ),
        (
            "fn f() -> Map[String, i32] { Map.empty() }",
            "`Map` has no function `empty`: `empty` is called `new` here, as in \
             `Map.new()`",
        ),
        (
            "fn f() -> i32 { Some(1).unwrap() }",
            "`Option` has no function `unwrap`: `unwrap` is called `expect` here, \
             as in `value.expect(message)`",
        ),
        (
            "fn f(items: Array[i32]) -> Option[usize] { items.index_of(3) }",
            "`Array[i32]` has no function `index_of`: `index_of` is called \
             `position` here, as in `value.position(fn(...) ...)`",
        ),
        (
            "fn f(text: String) -> usize { text.byte_length() }",
            "`String` has no function `byte_length`: `byte_length` is called \
             `byte_len` here, as in `value.byte_len()`",
        ),
        (
            "fn f() -> i32 { i32.MAX }",
            "`i32` has no function `MAX`: `MAX` is called `largest` here, as in \
             `i32.largest()`",
        ),
        (
            "fn f() -> Array[i32] { Array.filled(0, 3) }",
            "`Array[_]` has no function `filled`: `filled` is called `repeat` here, \
             as in `Array.repeat(item, count)`",
        ),
        (
            "fn f() -> usize { \"abc\".length() }",
            "`String` has no function `length`: `length` is called `byte_len` or \
             `char_len` here",
        ),
    ]);
}

// [MOD-32]
#[test]
fn a_field_with_the_name_of_a_function_elsewhere_names_the_function() {
    compare(&[(
        "fn f() -> usize { \"abc\".length }",
        "this is `String`, which is not a record: `length` is called `byte_len()` or \
             `char_len()` here",
    )]);
}

// [MOD-32]
#[test]
fn a_name_that_a_module_does_not_have_is_named() {
    compare(&[
        (
            "import std/database (Database)\n\nfn f() -> Unit does Database { Database.run(1) }",
            "the effect `Database` has no operation called `run`: `run` is called `execute` here",
        ),
        (
            "import std/database\n\nfn f() -> Unit { database.all(1) }",
            "the module `database` has nothing called `all`: `all` is called `query` here",
        ),
        (
            "import std/system/files\n\nfn f() -> Unit { files.read(\"x.txt\") }",
            "the module `files` has nothing called `read`: `read` is called `read_text` or \
             `read_bytes` here",
        ),
        (
            "import std/system/files (Files)\n\nfn f() -> Unit does Files { Files.mkdir(\"x\") }",
            "the effect `Files` has no operation called `mkdir`: `mkdir` is called \
             `Files.create_folder` here",
        ),
        (
            "import std/system/paths (basename)\n",
            "the module `std/system/paths` has nothing called `basename`: `basename` is called \
             `name` here",
        ),
        (
            "import std/system/embed\n\nfn f() -> String { embed.ending(\"a/b\") }",
            "the module `embed` has nothing called `ending`: it has `bytes`, `folder`, `text`",
        ),
        // Only the standard library can use its function `object`.
        (
            "import std/encoding (Value)\n\nfn f() -> Value { encoding.object([]) }",
            "the module `encoding` has nothing called `object`: `object` is called `Value.Object` \
             here",
        ),
    ]);
}

// [MOD-32]
#[test]
fn a_name_that_is_not_declared_is_named() {
    compare(&[
        (
            "fn f() -> Unit does Console { println(\"a\") }",
            "there is no name called `println` here: `println` is called `print_line` here",
        ),
        (
            "fn f() -> Map[String, i32] { HashMap.new() }",
            "there is no type called `HashMap` here: `HashMap` is called `Map` here",
        ),
        (
            "fn f() -> Option[i32] { Just(1) }",
            "`Option` has no variant called `Just`: `Just` is called `Some` here",
        ),
        (
            "fn f() -> Option[Regex] { None }",
            "`Regex` is not imported here: `Regex` is in `std/text/regex`: write \
             `import std/text/regex (Regex)` at the top of the file",
        ),
        (
            "fn f() -> i32 does Fail[String] { throw(\"a\") }",
            "there is no name called `throw` here: `throw` is called `Fail.raise` here",
        ),
    ]);
}

// [MOD-32], [TYP-20], [EXP-08]
#[test]
fn an_earlier_name_and_a_type_called_like_a_trait_lead_to_the_right_one() {
    compare(&[
        (
            "import std/system/env (Env)\nfn f() -> usize does Env { Env.args().len() }",
            "the effect `Env` has no operation called `args`: `args` is called `Env.arguments` here",
        ),
        (
            "import std/net/tcp (Tcp)\nfn f() -> i32 does Tcp { tcp.connected(\"a:1\", fn(_) 1).unwrap_or(0) }",
            "the module `tcp` has nothing called `connected`: `connected` is called `connect` here",
        ),
        (
            "import std/system/env\nfn f() -> i32 { env.in_memory(vars: []) { 1 } }",
            "`in_memory` has no parameter called `vars`: it has `variables`, `arguments`, `body`",
        ),
        (
            "import std/database (Row)\nfn g(row: Row) -> Row { row }\ntype Post = { id: i64 } deriving (Row)",
            "this is not a trait: `Row` is called `FromRow` in `std/database`: write \
             `import std/database (Row, FromRow)`",
        ),
    ]);
}

// [MOD-24], [MOD-32]
#[test]
fn a_function_with_the_other_name_of_a_missing_type_is_not_what_is_missing() {
    // `random.text` is also known as `token`.
    compare(&[
        (
            "import std/system/random\ntype Tokens = { id: i32 }\nfn f(_token: Token) -> Unit {}",
            "there is no type called `Token` here: did you mean `Tokens`?",
        ),
        (
            "import std/system/random (Random)\nfn f(_token: Token) -> Unit {}",
            "there is no type called `Token` here: ",
        ),
    ]);
}

// [MOD-08]
#[test]
fn a_module_that_is_not_there_is_not_all_that_is_said_about_a_known_name() {
    compare(&[(
        "import std/core/heap (Heap)\nfn f() -> Unit {}",
        "there is no module `std/core/heap`: `Heap` is called `SortedSet` in \
         `std/core/sorted_set`: write `import std/core/sorted_set (SortedSet)`",
    )]);
}

// [MOD-24]
#[test]
fn a_name_in_the_value_of_its_own_let_is_explained() {
    compare(&[
        (
            "fn f() -> i32 { let half = fn(n: i32) if n < 2 { 0 } else { half(n / 2) }; half(8) }",
            "there is no name called `half` here: a function in a `let` cannot call itself: write \
             `fn half(...) { ... }` outside of this function, with a parameter for each variable \
             that it uses",
        ),
        (
            "fn f() -> i32 { let late = 1 + late; late }",
            "there is no name called `late` here: `late` can be used only after the `let` that \
             declares it",
        ),
    ]);
}

// [MOD-32]
#[test]
fn a_name_that_only_looks_alike_is_not_suggested() {
    compare(&[(
        "fn f() -> Bool { true.nit() }",
        "`Bool` has no function `nit`: `Bool` is a type of the standard library: write a function of \
             your own and call it `nit(value)`",
    )]);
}

// [MOD-32]
#[test]
fn a_package_can_have_other_names_too() {
    let shapes = "//! file: shapes\npub type Shape =\n  /// also: Disc\n  | Circle(i32)\n  | Point\n\n\
                  /// The surface.\n/// also: surface\npub fn area(shape: Shape) -> i32 { 1 }\n\n\
                  /// also: hidden\nfn inside(shape: Shape) -> i32 { 1 }\n";
    let main = "//! file: main\nimport shapes (Shape)\n\n";
    let cases = [
        (
            "fn f(shape: Shape) -> i32 { shape.surface() }",
            "`Shape` has no function `surface`: `surface` is called `area` here, as \
             in `value.area()`",
        ),
        (
            "fn f() -> Shape { Disc(1) }",
            "`Shape` has no variant called `Disc`: `Disc` is called `Circle` here",
        ),
        (
            "fn f(shape: Shape) -> i32 { shape.hidden() }",
            "`Shape` has no function `hidden`: it has `area`; to add it, write \
             `pub fn hidden(shape: Shape)` in the file of `Shape`; `Shape` is declared in this file",
        ),
    ];
    for (code, wanted) in cases {
        let program = format!("{shapes}{main}{code}\n");
        let said = said(&program::compile(&program));
        assert!(said.lines().any(|line| line == wanted), "{code}\n{said}");
    }
}

// [MOD-32], [EXP-39]
#[test]
fn a_name_of_several_traits_that_the_type_has_another_word_for_says_only_that() {
    compare(&[(
        "import std/core/sorted_set (SortedSet)\n\n\
         fn f(names: SortedSet[String]) -> Option[String] { names.min() }",
        "`SortedSet[String]` has no function `min`: `min` is called `first` here",
    )]);
}

// [EXP-64]
#[test]
fn a_function_for_another_type_says_which_one_it_takes() {
    compare(&[(
        "type User = { name: String }\ntype Person = { name: String }\n\
         fn greet(user: Person) -> String { user.name }\n\
         fn f(user: User) -> String { user.greet() }",
        "`greet` takes a value of `Person` first, so it cannot be called on this `User`: this function is called \
         as `greet(user)`, where `user` is of type `Person`, not this `User`",
    )]);
}

// [EFF-18]
#[test]
fn a_question_after_an_option_shows_how_to_give_none_as_well() {
    let none = "to give `None` as well, write `let Some(value) = ... else { return None }`";
    let first = "`?` needs a `Result`, but this is `Option[i32]`: write `.ok_or(error)?`, which fails with \
                 `error` if there is no value";
    let both = format!("{first}; {none}");
    compare(&[
        (
            "fn f(items: Array[i32]) -> Option[i32] { Some(items.first()? + 1) }",
            &both,
        ),
        // Nothing here gives an `Option`.
        (
            "fn f(items: Array[i32]) -> i32 { items.first()? + 1 }",
            first,
        ),
    ]);
}

// [TYP-91]
#[test]
fn the_hash_of_a_key_is_not_for_programs() {
    let by_hand = "type Name = { text: String } deriving (Eq)\n\n\
        impl Ord for Name {\n  fn compare(self, other: Self) -> Ordering { self.text.compare(other.text) }\n  \
        fn _hash(self) -> u64 { 7 }\n}";
    compare(&[
        (by_hand, "the trait `Ord` has no function called `_hash`: "),
        (
            "fn f(name: String) -> u64 { Ord._hash(name) }",
            "the trait `Ord` has no function called `_hash`: ",
        ),
        // What `deriving` writes has it, and calls it.
        ("type Name = { text: String } deriving (Eq, Ord)", ""),
    ]);
    for code in [
        "fn f(name: String) -> u64 { name._hash() }",
        "fn f[T: Ord](name: T) -> u64 { name._hash() }",
    ] {
        let said = said(&program::compile(code));
        assert!(said.contains("has no function `_hash`"), "{said}");
        assert!(!said.contains("did you mean"), "{said}");
    }
}

// [EXP-39]
#[test]
fn a_function_of_its_own_is_called_by_its_name() {
    compare(&[
        (
            "import std/time (Date)\n\nfn is_shown(day: Date) -> Bool { day == day }\n\n\
             fn f(day: Date) -> Bool { day.is_shown() }",
            "`Date` has no function `is_shown`: `is_shown` is a function of its own, \
             so write `is_shown(day)`",
        ),
        (
            "import std/system/paths\n\nfn f() -> String { \"a/b\".normalize() }\n\n\
             fn g() -> String { paths.name(\"a/b\") }",
            "`String` has no function `normalize`: `normalize` is a function of its own, \
             so write `paths.normalize(value)`",
        ),
    ]);
}

// [MOD-24]
#[test]
fn a_variable_that_hides_a_module_is_named() {
    let note = "give the parameter another name, so that";
    compare(&[
        (
            "import std/system/paths\n\nfn f(paths: String) -> String { paths.name(paths) }",
            &format!(
                "`paths` is a parameter here, and not the module `std/system/paths`: {note} `paths.name(...)` \
                 is the function of the module"
            ),
        ),
        (
            "import std/encoding (Value)\nimport std/encoding/json\n\n\
             fn f(json: Value) -> String { json.encode(json) }",
            &format!(
                "`json` is a parameter here, and not the module `std/encoding/json`: {note} \
                 `json.encode(...)` is the function of the module"
            ),
        ),
    ]);
}

// [ARC-22]
#[test]
fn a_record_that_takes_over_fields_and_an_impl_without_a_trait_have_one_message() {
    compare(&[
        (
            "type User = { name: String, age: i32 }\n\n\
             fn older(user: User) -> User { User { ...user, age: 4 } }",
            "the type is that of the record after `..`, so its name is left out: write \
             `{ ..user, age: 4 }`: ",
        ),
        (
            "type Point = { x: i32 }\n\nimpl Point { fn sum(self) -> i32 { self.x } }",
            "`impl` is for a trait, as in `impl Display for Point`; to add a function to `Point`, \
             write it without `impl`, as in `fn show(value: Point) -> String`, and call it with \
             `value.show()`: ",
        ),
    ]);
}

// [ARC-22], [TYP-34]
#[test]
fn an_impl_of_a_type_with_parameters_and_a_bound_of_an_associated_type_have_one_message() {
    compare(&[
        (
            "type Box[T] = { item: T }\n\nimpl[T] Box[T] {\n  fn get(self) -> T { self.item }\n}",
            "`impl` is for a trait, as in `impl[T] Display for Box[T]`; to add a function to \
             `Box`, write it without `impl`, as in `fn show[T](value: Box[T]) -> String`, and call \
             it with `value.show()`: ",
        ),
        (
            "type Pair[A, B] = { a: A, b: B }\n\nimpl Pair[i32, B] { fn sum(self) -> i32 { 1 } }",
            "`impl` is for a trait, as in `impl[B] Display for Pair[i32, B]`; to add a function to \
             `Pair`, write it without `impl`, as in `fn show[B](value: Pair[i32, B]) -> String`, \
             and call it with `value.show()`: ",
        ),
        (
            "trait Graph {\n  type Node: Eq + Ord\n  fn next(self) -> Self.Node\n}",
            "`type Node` in a trait cannot say which traits it needs; write that at the function \
             that needs them, as in `fn f[T: Ord, A: Trait[Node = T]](a: A)`: ",
        ),
    ]);
}

// [EXP-42], [TYP-20]
#[test]
fn a_part_of_an_array_and_the_text_of_a_value_are_explained() {
    compare(&[
        (
            "fn f(items: Array[i32]) -> Array[i32] { items[1..3] }",
            "`[ ]` takes one position, and this is a range: for a part of an array, write \
             `items.slice(from, to)`",
        ),
        (
            "type User = { name: String }\n\n\
             fn f(user: User) -> Unit does Console { print_line(user) }",
            "`User` does not implement `Display`: `print_line` needs this for its type parameter \
             `T`; then `.debug()` shows it to developers; to show it to people, write `impl \
             Display for User`; add `deriving (Debug)` to this type",
        ),
    ]);
}

// [LEX-19]
#[test]
fn a_tag_with_its_module_says_how_a_tag_is_written() {
    compare(&[(
        "import std/text/regex\n\nfn f() -> Bool { regex.regex\"a+\".is_match(\"a\") }",
        "a tag is written without its module: import it by its name, with `(regex)` after the \
         module, and write `regex\"...\"`: ",
    )]);
}

// [EFF-07]
#[test]
fn a_stream_that_fails_in_two_ways_says_how_one_is_named() {
    compare(&[(
        "import std/core/stream (Stream)\n\nfn f(s: Stream[i32, (Fail[i64], Fail[String])]) -> Unit {\n  \
         let _ = s.map_err(fn(error) \"${error}\")\n}",
        "`stream` of `map_err` should be `Stream[_, Fail[_]]`, but is `Stream[i32, (Fail[i64], \
         Fail[String])]`, which has the same effect several times: write the type of the one that \
         is meant, as in `fn(error: i64) ...`",
    )]);
}

// [EFF-07], [PRG-120]
#[test]
fn a_stream_with_fewer_effects_says_how_a_function_leaves_room_for_more() {
    let source = "import std/core/stream (Stream)\nimport std/time (Clock)\n\n\
                  effect Shop { fn next() -> i32 }\n\n\
                  fn sales() -> Stream[i32, Shop] { Stream.unfold(1, fn(at) Some((Shop.next(), at)), fn(_) ()) }\n\n\
                  fn all(sales: Stream[i32, (Clock, Shop)]) -> Unit { let _ = sales }\n\n\
                  fn f() -> Unit { all(sales().map(fn(sale) sale + 1)) }";
    let said = said(&program::compile(source));
    let advice = "declare the function that it comes from with a type parameter for more effects, \
                  as in `fn f[E](...) -> Stream[i32, (Shop, E)]`";
    assert!(said.contains(advice), "{said}");
}

// [TYP-15]
#[test]
fn a_range_and_a_text_say_how_they_become_an_array() {
    compare(&[
        (
            "fn sum(all: Array[i32]) -> i32 { all.sum() }\n\nfn f() -> i32 { sum(0..3) }",
            "`all` of `sum` should be `Array[i32]`, but is `Range[i32]`: for an array of its \
             values, write `value.to_array()`",
        ),
        (
            "fn send(bytes: Array[u8]) -> Unit { let _ = bytes }\n\nfn f() -> Unit { send(\"a\") }",
            "`bytes` of `send` should be `Array[u8]`, but is `String`: for its bytes, write \
             `text.to_bytes()`",
        ),
    ]);
}

// [MOD-32], [TYP-15]
#[test]
fn bytes_where_code_that_writes_is_needed_name_the_function_beside_it() {
    compare(&[(
        "import std/system/files (FileError, Files)\n\n\
         fn save() -> Unit does Files, Fail[FileError] { files.write(\"a\", \"tea\")? }",
        "`body` of `write` should be `fn(File) -> Unit does Files`, but is `String`: write \
         `write_text` to pass the text directly",
    )]);
}
