//! What formatted code looks like.

use asterion_fmt::FormatError;

const MESSY: &str = include_str!("../cases/messy.ast");

// [ARC-24]
#[test]
fn messy_code_becomes_tidy() {
    let formatted = asterion_fmt::format(MESSY).unwrap();
    assert_eq!(asterion_fmt::format(&formatted).unwrap(), formatted);
    insta::assert_snapshot!(formatted);
}

#[test]
fn code_with_errors_is_left_alone() {
    let result = asterion_fmt::format("fn f( -> Unit { }");
    assert!(matches!(result, Err(FormatError::Syntax(errors)) if !errors.is_empty()));
}

#[test]
fn empty_files_stay_empty() {
    assert_eq!(asterion_fmt::format("").unwrap(), "");
    assert_eq!(asterion_fmt::format("\n\n").unwrap(), "");
}

// [EXP-26]
#[test]
fn a_closure_has_no_space_after_fn() {
    let code =
        "fn f() -> fn(i32) -> i32 { fn  ( a ,)a+1 }\nlet g: fn() -> i32 = fn ( ) -> i32 { 1 }\n";
    let tidy = "fn f() -> fn(i32) -> i32 { fn(a) a + 1 }\nlet g: fn() -> i32 = fn() -> i32 { 1 }\n";
    assert_eq!(asterion_fmt::format(code).unwrap(), tidy);
}

// [EXP-49]
#[test]
fn nothing_follows_the_rest_of_a_list() {
    let code = "fn f(a: List[i32]) -> List[i32] {\n  let [ b,.. c , ]=a\n  [b,b, .. c,]\n}\n";
    let tidy = "fn f(a: List[i32]) -> List[i32] {\n  let [b, ..c] = a\n  [b, b, ..c]\n}\n";
    assert_eq!(asterion_fmt::format(code).unwrap(), tidy);

    let long = format!("let a: List[i32] = [\n  {},\n  ..b\n]\n", "1".repeat(95));
    assert_eq!(asterion_fmt::format(&long).unwrap(), long);
}

// [MOD-08]
#[test]
fn the_names_of_an_import_follow_with() {
    let format = |text: &str| asterion_fmt::format(text).unwrap();
    assert_eq!(
        format("import  domain/order   as o with  Order,confirm\n"),
        "import domain/order as o with Order, confirm\n"
    );
    assert_eq!(
        format("import domain/order\n  with Order,\n  confirm\n"),
        "import domain/order with Order, confirm\n"
    );
    let long = "import ui/html with Html, button, class, disabled, div, h1, h2, li, on_click, \
                paragraph, text, ul, more\n";
    let wrapped = "import ui/html with\n  Html,\n  button,\n  class,\n  disabled,\n  div,\n  h1,\n  \
                   h2,\n  li,\n  on_click,\n  paragraph,\n  text,\n  ul,\n  more\n";
    assert_eq!(format(long), wrapped);
    assert_eq!(format(wrapped), wrapped);
    let commented = "import ui/html with\n  // the page\n  Html,\n  button // a button\n";
    assert_eq!(format(commented), commented);
}
