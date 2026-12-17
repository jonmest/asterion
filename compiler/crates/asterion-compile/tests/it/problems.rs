//! Programs that cannot be compiled.

use insta::assert_snapshot;

use crate::program;

/// The problems of a program that does not compile.
fn problems(text: &str) -> String {
    let compilation = program::compile(text);
    assert!(compilation.program.is_none());
    program::problems(&compilation).join("\n")
}

#[test]
fn not_supported_yet() {
    assert_snapshot!(problems(include_str!("../cases/unsupported.ast")));
}

// [TYP-02] [TYP-03]
#[test]
fn implementations_for_types_that_are_not_supported() {
    let code = "
trait Show { fn show(self) -> i32 { 1 } }
trait Named: Show {}
trait Read { fn read(self) -> i32 / {Fail[f64]} }
impl Show for f64 {}
impl[T] Show for Option[T] {}
impl Show for (i32, Char) {}
impl Named for Option[f64] {}
";
    assert_snapshot!(problems(code));
}

// [ARC-02]
#[test]
fn every_function_of_a_trait_is_checked() {
    let code = "
trait Read {
  fn number(self) -> i32 / {Fail[f64]}
  fn letter(self) -> i32 / {Fail[Char]}
}
";
    assert_snapshot!(problems(code));
}

#[test]
fn every_step_reports_its_errors() {
    for (code, rule) in [
        ("fn f( -> Unit {}", "GRM-21"),
        ("fn f() -> Unit { g() }", "MOD-24"),
        ("import a\n", "MOD-08"),
        ("fn f() -> i32 { true }", "TYP-15"),
        ("fn f() -> i32 { 1.5 }", "TYP-17"),
    ] {
        let problems = problems(code);
        assert!(problems.contains(rule), "{code}\n{problems}");
    }
}

#[test]
fn warnings_do_not_stop_the_program() {
    let compilation = program::compile("fn f() -> Unit { let x = 1 }");
    assert_eq!(program::problems(&compilation).len(), 1);
    assert!(compilation.program.is_some());
}

#[test]
fn problems_are_sorted_by_their_place() {
    let problems = problems(
        "//! file: b\nfn f() -> i32 { true }\nfn g() -> Unit { let x = 1 }\n//! file: a\nfn h() -> Unit { x }",
    );
    let places = problems.lines().map(|line| line.split_once(' ').unwrap().0);
    assert_eq!(
        places.collect::<Vec<_>>(),
        ["a.ast:1", "b.ast:1", "b.ast:2"]
    );
}
