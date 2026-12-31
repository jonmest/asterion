//! A top-level `let` with a literal and no written type, as other code sees it (TYP-16).

use crate::project::Project;

// [TYP-16]
#[test]
fn a_literal_has_its_type_where_the_value_is_used() {
    let cases = [
        ("let limit = 10\nfn f() -> i32 { limit }", None),
        ("let limit = 10\nfn f() -> i64 { limit }", Some("`i32`")),
        ("let rate = 0.25\nfn f() -> f64 { rate }", None),
        ("let rate = 0.25\nfn f() -> f32 { rate }", Some("`f64`")),
        ("let name = \"tea\"\nfn f() -> String { name }", None),
        (
            "let name = \"tea\"\nfn f() -> i32 { name }",
            Some("`String`"),
        ),
        ("let on = true\nfn f() -> Bool { on }", None),
        ("let mark = 'x'\nfn f() -> Char { mark }", None),
        ("let mark = 'x'\nfn f() -> String { mark }", Some("`Char`")),
        ("let debt = -3\nfn f() -> i32 { debt }", None),
        ("let byte = 7u8\nfn f() -> u8 { byte }", None),
        ("let byte = 7u8\nfn f() -> i32 { byte }", Some("`u8`")),
    ];
    for (program, expected) in cases {
        let problems = Project::new(program).problems();
        match expected {
            None => assert!(problems.is_empty(), "{program}\n{problems:#?}"),
            Some(ty) => {
                assert!(
                    problems.len() == 1 && problems[0].contains(ty),
                    "{program}\n{problems:#?}"
                );
            }
        }
    }
}

// [TYP-16]
#[test]
fn another_module_sees_the_type_of_a_public_literal() {
    let library = "//! file: shop\npub let limit = 10\npub let rate = 0.5\n";
    let good = format!(
        "{library}//! file: main\nimport shop\nfn f() -> i32 {{ shop.limit }}\nfn g() -> f64 {{ shop.rate }}\n"
    );
    let problems = Project::new(&good).problems();
    assert!(problems.is_empty(), "{problems:#?}");
    let bad = format!("{library}//! file: main\nimport shop\nfn f() -> i64 {{ shop.limit }}\n");
    let problems = Project::new(&bad).problems();
    assert!(
        problems.len() == 1 && problems[0].contains("`i32`"),
        "{problems:#?}"
    );
}

// [TYP-16]
#[test]
fn a_number_that_does_not_fit_is_one_message_that_names_the_type() {
    let problems = Project::new("let big = 5000000000\nfn f() -> i64 { big }").problems();
    assert_eq!(
        problems,
        [
            "main:1 error[TYP-16] `big`: a top-level `let` needs a type, because `5000000000` is \
             too large for `i32`, which ends at 2147483647: write `let big: i64 = ...`"
        ]
    );
}
