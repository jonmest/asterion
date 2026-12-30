//! Pipelines and the gap `_` in a call: how they are read, and what is said about other forms.

use asterion_syntax::Entry;

use crate::cases;
use crate::errors::errors;

/// The structure of code without a mistake.
fn tree(code: &str) -> String {
    cases::meaning(&cases::assert_valid(Entry::Fragment, code).syntax())
}

/// Checks that `code` has only the error `expected`.
fn says(code: &str, expected: &str) {
    assert_eq!(
        errors(Entry::Fragment, code),
        format!("{expected}\n"),
        "{code}"
    );
}

// [EXP-11], [GRM-16]
#[test]
fn a_gap_is_a_whole_argument_of_any_call() {
    assert_eq!(
        tree("f(_, a)"),
        "SourceFile(ExprStmt(CallExpr(NameExpr(f) ArgList(( Arg(_) Arg(NameExpr(a)) )))))"
    );
    assert_eq!(
        tree("a.f(b, key: _)"),
        "SourceFile(ExprStmt(CallExpr(FieldExpr(NameExpr(a) . f) \
         ArgList(( Arg(NameExpr(b)) Arg(key : _) )))))"
    );
    assert_eq!(tree("f(\n  _,\n  a,\n)"), tree("f(_, a)"));
}

// [EXP-10], [GRM-16]
#[test]
fn a_function_stands_after_the_sign_of_a_pipeline() {
    let after = |code: &str| {
        let tree = tree(&format!("x |> {code}"));
        let start = "SourceFile(ExprStmt(PipeExpr(NameExpr(x) |> ";
        let tree = tree.strip_prefix(start).unwrap().to_owned();
        tree.strip_suffix(")))").unwrap().to_owned()
    };
    // What stands there is read as it is elsewhere.
    for code in [
        "f",
        "a.f",
        "Order.new",
        "a.b.C.f",
        "f(_, a)",
        "a.f(_)",
        "(fn(y) y)",
        "(f)",
        "f(a)",
    ] {
        let alone = tree(code);
        let alone = alone.strip_prefix("SourceFile(ExprStmt(").unwrap();
        assert_eq!(after(code), alone.strip_suffix("))").unwrap(), "{code}");
    }
    // A `?` is about what the function gives.
    let question =
        |code: &str| tree(code).starts_with("SourceFile(ExprStmt(QuestionExpr(PipeExpr(");
    assert!(question("x |> f?"));
    assert!(question("x |> f(_, y)?"));
    assert!(!question("x |> (f?)"));
}

// [EXP-10], [GRM-12], [GRM-16], [GRM-21]
#[test]
fn something_else_after_the_sign_of_a_pipeline_says_what_to_write() {
    says(
        "x |> fn(n) n + 1",
        "1:6 GRM-12 a closure after `|>` needs parentheses: write `|> (fn(n) n + 1)`",
    );
    says(
        "x |> f.abs(_).round() + 1",
        "1:1 GRM-16 a pipeline before `.round` needs parentheses: write `(x |> f.abs(_)).round`",
    );
    says(
        "x |> parse?.abs()",
        "1:1 GRM-16 a pipeline before `.abs` needs parentheses: write `(x |> parse?).abs`",
    );
    let one = "after `|>` stands a name, one call, or code in parentheses, as in `x |> (f(y)(z))`";
    for (code, column) in [("x |> f(y)(z)", 10), ("x |> fs[0]", 8), ("x |> pair.0", 10)] {
        says(code, &format!("1:{column} GRM-16 {one}"));
    }
    let function = "a function stands after `|>`: a name, a call with `_` for the value, or code in \
                    parentheses, as in `x |> f`, `x |> f(_, y)`, or `x |> (fn(n) n + 1)`";
    for code in ["x |> 1", "x |> _", "x |>"] {
        let shown = errors(Entry::Fragment, code);
        assert!(shown.contains(function), "{code}\n{shown}");
        assert_eq!(shown.lines().count(), 1, "{code}\n{shown}");
    }
}

// [EXP-11], [GRM-16]
#[test]
fn a_gap_in_another_place_says_what_to_write() {
    let call = "`_` stands only for a whole argument of a call, as in `f(_, 1)`;";
    let closure = "elsewhere, write a closure, as in `fn(value) value + 1`";
    for (code, column) in [
        ("f(_ + 1)", 3),
        ("f((_))", 4),
        ("f([_])", 4),
        ("\"${_}\"", 4),
        ("f(1 + _)", 7),
        ("Order { id: _ }", 13),
    ] {
        says(code, &format!("1:{column} GRM-16 {call} {closure}"));
    }
    for (code, shown) in [
        ("f(_.name)", "name"),
        ("_.name", "name"),
        ("f(_.name())", "name()"),
        ("f(_.name(1))", "name(...)"),
    ] {
        let column = code.find('_').unwrap() + 1;
        let closure = format!("write a closure, as in `fn(value) value.{shown}`");
        says(code, &format!("1:{column} GRM-16 {call} {closure}"));
    }
}
