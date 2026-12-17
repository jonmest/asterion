//! Programs with and without mistakes in `tests/cases/`.

use std::fmt::Write;

use insta::assert_snapshot;

use crate::project::Project;

fn split(cases: &'static str) -> impl Iterator<Item = &'static str> {
    cases.trim_end_matches('\n').split("\n----\n")
}

/// All programs, each with its problems.
fn report(cases: &'static str) -> String {
    let mut report = String::new();
    for case in split(cases) {
        let problems = Project::new(case).problems();
        assert!(!problems.is_empty(), "should have a problem:\n{case}");
        writeln!(report, "{case}\n=> {}\n", problems.join("\n=> ")).unwrap();
    }
    report
}

// [MOD-06], [MOD-08], [MOD-11], [MOD-24]
#[test]
fn valid_programs() {
    for case in split(include_str!("../cases/valid.txt")) {
        let problems = Project::new(case).problems();
        assert!(problems.is_empty(), "{case}\n{}", problems.join("\n"));
    }
}

// [MOD-04], [MOD-05], [MOD-08], [MOD-10], [MOD-11], [MOD-12], [MOD-22]
#[test]
fn mistakes_with_modules() {
    assert_snapshot!(report(include_str!("../cases/modules_invalid.txt")));
}

// [MOD-24], [MOD-29], [GRM-08]
#[test]
fn mistakes_with_names() {
    assert_snapshot!(report(include_str!("../cases/names_invalid.txt")));
}

// [TYP-19], [TYP-38]
#[test]
fn mistakes_in_traits() {
    assert_snapshot!(report(include_str!("../cases/traits_invalid.txt")));
}

#[test]
fn mistakes_in_code() {
    assert_snapshot!(report(include_str!("../cases/code_invalid.txt")));
}

#[test]
fn example_programs() {
    let api = include_str!("../../../../../design/examples/shop_api/src/lib.ast");
    let order = include_str!("../../../../../design/examples/shop_backend/src/domain/order.ast");
    let decimal = "pub type Decimal = | Zero\npub fn zero() -> Decimal { Zero }";
    let program = format!(
        "//! file: shop_api\n{api}//! file: domain/order\n{order}//! file: std/decimal\n{decimal}"
    );
    let problems = Project::new(&program).problems();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
