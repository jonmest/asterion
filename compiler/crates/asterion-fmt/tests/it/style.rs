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

// [EXP-49]
#[test]
fn nothing_follows_the_rest_of_a_list() {
    let code = "fn f(a: List[i32]) -> List[i32] {\n  let [ b,.. c , ]=a\n  [b,b, .. c,]\n}\n";
    let tidy = "fn f(a: List[i32]) -> List[i32] {\n  let [b, ..c] = a\n  [b, b, ..c]\n}\n";
    assert_eq!(asterion_fmt::format(code).unwrap(), tidy);

    let long = format!("let a: List[i32] = [\n  {},\n  ..b\n]\n", "1".repeat(95));
    assert_eq!(asterion_fmt::format(&long).unwrap(), long);
}
