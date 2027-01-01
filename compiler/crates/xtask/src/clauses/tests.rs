use super::{Operations, pieces, rewrite};
use crate::files::TextFile;

const EFFECT: &str = "effect Stock {
  fn left(item: String) -> i32
  fn take(item: String) -> i32 does Fail[String]
  fn note(text: String) -> Unit
}
";

/// The clauses of a `handle` after the rewriting, and what was listed.
fn rewritten(clauses: &str) -> (String, String) {
    let text =
        |clauses: &str| format!("{EFFECT}\nfn f() -> i32 {{ handle g() {{ {clauses} }} }}\n");
    let mut file = TextFile {
        path: "a.ast".to_owned(),
        text: text(clauses),
    };
    let piece = pieces::whole(&file).unwrap();
    let mut operations = Operations::default();
    operations.add("a.ast", &piece.parsed());
    let fail = "effect Fail[X] {\n  fn raise(error: X) -> Never\n}\n";
    operations.add("fail.ast", &asterion_syntax::parse(fail).syntax());
    let mut out = Vec::new();
    rewrite(&piece, &mut file, &operations, &mut out).unwrap();
    let start = text("").len() - " } }\n".len() - 1;
    let end = file.text.len() - " } }\n".len();
    let clauses = file.text.get(start..end).unwrap().trim().to_owned();
    (clauses, String::from_utf8(out).unwrap())
}

#[test]
fn a_clause_that_ends_with_resume_keeps_the_value() {
    let same = [
        ("Stock.left(_) => resume(1)", "Stock.left(_) => 1"),
        ("Stock.take(_) => resume(Ok(1))", "Stock.take(_) => 1"),
        (
            "Stock.take(_) => resume(Err(\"no\"))",
            "Stock.take(_) => Fail.raise(\"no\")",
        ),
        ("Stock.take(a) => resume(h(a))", "Stock.take(a) => h(a)?"),
        (
            "Stock.take(a) => resume(if a { Ok(1) } else { h(a) })",
            "Stock.take(a) => if a { 1 } else { h(a)? }",
        ),
        (
            "Stock.take(a) => resume(attempt { h(a)? + 1 })",
            "Stock.take(a) => { h(a)? + 1 }",
        ),
        (
            "Stock.note(a) => { print_line(a); resume(()) }",
            "Stock.note(a) => { print_line(a) }",
        ),
    ];
    for (before, after) in same {
        assert_eq!(rewritten(before), (after.to_owned(), String::new()));
    }
}

#[test]
fn a_clause_without_resume_ends_the_handle() {
    let same = [
        ("Fail.raise(_) => 0", "Fail.raise(_) => stop 0"),
        ("Stock.note(_) => ()", "Stock.note(_) => stop"),
        (
            "Stock.left(_) => panic(\"no\")",
            "Stock.left(_) => panic(\"no\")",
        ),
        (
            "Stock.left(a) => if a { resume(1) } else { 2 }",
            "Stock.left(a) => if a { 1 } else { stop 2 }",
        ),
        (
            "Stock.left(a) => { h(a); 2 }",
            "Stock.left(a) => { h(a); stop 2 }",
        ),
        (
            "Stock.left(a) => if a { resume(1) }",
            "Stock.left(a) => if a { 1 } else { stop }",
        ),
    ];
    for (before, after) in same {
        let (found, notes) = rewritten(before);
        assert_eq!(found, after);
        assert_eq!(notes, "");
    }
}

#[test]
fn what_a_person_has_to_look_at_is_listed() {
    let goes_on = "Stock.left(a) => if a { resume(1) + 1 } else { 2 }";
    let (found, notes) = rewritten(goes_on);
    assert_eq!(
        found,
        "Stock.left(a) => if a { resume(1) + 1 } else { stop 2 }"
    );
    assert_eq!(notes, "a.ast:7: `Stock.left` goes on after `resume`\n");
    let (_, notes) = rewritten("Stock.left(a) => { let b = h(a)?; resume(b) }");
    assert_eq!(notes, "a.ast:7: `Stock.left` fails with `h(a)?`\n");
}

#[test]
fn deferred_code_that_runs_after_a_resume_keeps_it_there() {
    let clause = "Stock.left(_) => { defer { done() }; resume(1) }";
    let (after, notes) = rewritten(clause);
    assert_eq!(after, clause);
    assert!(notes.contains("goes on after `resume`"), "{notes}");
}
