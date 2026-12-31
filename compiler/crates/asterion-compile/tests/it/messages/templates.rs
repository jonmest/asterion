//! What the messages say about the trait that makes the values of a text with a tag (EXP-29).

use crate::program;

const TRAITS: &str = "pub trait A { fn a(self) -> i32 }
impl A for i32 { fn a(self) -> i32 { self } }
impl A for String { fn a(self) -> i32 { self.byte_len().try_to_i32().unwrap_or(0) } }
";

/// The problems of a program with `rest` after the traits, each with its rule.
fn problems(rest: &str) -> Vec<String> {
    let found = program::problems(&program::compile(&format!("{TRAITS}{rest}")));
    let without_place = |problem: &String| {
        let said = problem.split_once(" error[");
        said.map_or(problem.clone(), |(_, said)| said.to_owned())
    };
    found.iter().map(without_place).collect()
}

// [EXP-29]
#[test]
fn a_tag_says_which_trait_makes_its_values() {
    let tag = "fn t(_text: Array[String], values: Array[i32] from A) -> usize { values.len() }\n";
    let with = |rest: &str| problems(&format!("{tag}{rest}"));
    let none = Vec::<String>::new();
    assert_eq!(with("fn f() -> usize { t\"${1} ${\"a\"}\" }"), none);
    // A call gives it the values themselves.
    assert_eq!(with("fn f() -> usize { t([\"a\", \"\"], [1]) }"), none);
    // Each template has its own trait, also one in a `${}`.
    let inside = "fn u(_text: Array[String], values: Array[Bool]) -> i32 { if values[0] { 1 } else { 2 } }\n\
                  fn f() -> usize { t\"${u\"${true}\"} ${\"a\"}\" }";
    assert_eq!(with(inside), none);
    assert_eq!(
        with("fn f() -> usize { t\"${true}\" }"),
        ["TYP-20] `Bool` does not implement `A`"]
    );
    // A function called `embed` has no meaning of its own.
    let embed = "pub type V = { a: i32 }\npub fn embed(a: i32) -> V { V { a } }\n\
                 fn v(_text: Array[String], values: Array[V]) -> usize { values.len() }\n\
                 fn f() -> usize { v\"${1}\" }";
    assert_eq!(
        problems(embed),
        ["TYP-15] this element should be `V`, but is `i32`"]
    );
}

// [EXP-29]
#[test]
fn the_trait_for_the_values_stands_at_one_place_and_can_make_them() {
    let place = "EXP-29] `from` is only for a function that is the tag of a text, after the second \
                 of its two parameters, as in `fn sql(text: Array[String], values: Array[SqlPart] \
                 from ToSql)`";
    let cannot = |name: &str, made: &str| {
        format!(
            "EXP-29] `{name}` cannot make the values of this template: it needs one function without a \
             body that takes `self` alone and gives `{made}`, as in `fn make(self) -> {made}`"
        )
    };
    for code in [
        "fn t(_a: Array[String] from A, _b: Array[i32]) -> i32 { 1 }",
        "fn t(_a: Array[i32] from A) -> i32 { 1 }",
        "fn t(_a: i32, _b: Array[i32] from A, _c: i32) -> i32 { 1 }",
        "trait T { fn t(a: Array[String], b: Array[i32] from A) -> i32 }",
    ] {
        assert_eq!(problems(code), [place], "{code}");
    }
    let values =
        |of: &str, rest: &str| format!("fn t(_a: Array[String], _b: {of}) -> i32 {{ 1 }}\n{rest}");
    assert_eq!(
        problems(&values("Array[String] from A", "")),
        [cannot("A", "String")]
    );
    for wrong in [
        "trait B { fn b(self) -> i32\n fn c(self) -> i32 }",
        "trait B { fn b(self) -> i32 { 1 } }",
        "trait B { fn b(self, more: i32) -> i32 }",
        "trait B { fn b() -> i32 }",
        "trait B { fn b(self) -> Self }",
        "trait B { fn b[T](self) -> i32 }",
    ] {
        let found = problems(&values("Array[i32] from B", wrong));
        assert_eq!(found, [cannot("B", "i32")], "{wrong}");
    }
    // Another function that has a body is no way to make a value.
    let more = "trait B { fn b(self) -> i32\n fn c(self) -> i32 { 1 } }";
    assert_eq!(
        problems(&values("Array[i32] from B", more)),
        Vec::<String>::new()
    );
    assert_eq!(
        problems(&values("i32 from A", "")),
        [
            "EXP-29] `from` can be used only at a parameter that is an array, as in `values: \
             Array[SqlPart] from ToSql`"
        ]
    );
    assert_eq!(
        problems(&values("Array[i32] from B", "type B = { c: i32 }")).len(),
        1
    );
}
