//! Imports with names, and records that take over the fields of another one: how they are written, and
//! what is said about other forms.

use asterion_syntax::Entry;

use crate::cases;
use crate::errors::errors;

/// The structure of code without a mistake.
fn read(entry: Entry, code: &str) -> String {
    cases::meaning(&cases::assert_valid(entry, code).syntax())
}

fn tree(code: &str) -> String {
    read(Entry::Fragment, code)
}

// [MOD-08], [GRM-02]
#[test]
fn the_names_of_an_import_stand_in_parentheses() {
    let import = |code: &str| {
        let tree = read(Entry::File, code);
        let start = "SourceFile(Import(import a / b";
        tree.strip_prefix(start).unwrap().trim_start().to_owned()
    };
    let names = "ImportList(( ImportName(C) ImportName(d) ))";
    assert_eq!(import("import a/b"), "))");
    assert_eq!(import("import a/b (C, d)"), format!("{names}))"));
    assert_eq!(import("import a/b (\n  C,\n  d,\n)"), format!("{names}))"));
    let with_alias = format!("{names} as e))");
    assert_eq!(import("import a/b (C, d) as e"), with_alias);
    assert_eq!(import("import a/b (\n  C,\n  d,\n) as e"), with_alias);
    assert_eq!(
        tree("pub(pkg) import a (B)"),
        "SourceFile(Import(Visibility(pub ( pkg )) import a ImportList(( ImportName(B) ))))"
    );
}

// [EXP-23], [GRM-18]
#[test]
fn a_record_with_changes_starts_with_two_dots() {
    assert_eq!(
        tree("{ ..a, b, c: 1 }"),
        "SourceFile(ExprStmt(UpdateExpr({ RestExpr(.. NameExpr(a)) RecordExprField(b) \
         RecordExprField(c : Literal(1)) })))"
    );
    let same = [
        "{ ..a, b: 1 }",
        "{\n  ..a,\n  b: 1,\n}",
        "{ .. a , b : 1 , }",
        "{ ..(a), b: (1) }",
    ];
    for code in same {
        assert_eq!(tree(code), tree(same[0]), "{code}");
    }
    // Any expression, also one with braces of its own, and also in a header.
    for code in [
        "{ ..f(a)?.b[0], c }",
        "{ ..{ ..a, b }, c }",
        "{ ..if a { b } else { c }, d }",
        "{ ..a { b }, c }",
        "f({ ..a, b })",
        "match { ..a, b } { _ => 1 }",
        "let a = { ..a, b: { ..a.b, c: 1 } }",
        "fn(a) { ..a, b }",
        "match a { a => { ..a, b } }",
    ] {
        assert!(tree(code).contains("UpdateExpr("), "{code}");
    }
}

/// Checks that `code` has only the error `expected`.
fn says(entry: Entry, code: &str, expected: &str) {
    assert_eq!(errors(entry, code), format!("{expected}\n"), "{code}");
}

// [EXP-23], [GRM-21]
#[test]
fn a_changed_record_in_another_form_says_how_it_is_written() {
    let says = |code: &str, expected: &str| says(Entry::Fragment, code, expected);
    let differs = "a record that differs in some fields is written with `..`:";
    for (code, column, record) in [
        ("{ a with b, c: 1 }", 5, "{ ..a, b, c: 1 }"),
        ("{ f(a)?.b with c: 1 }", 11, "{ ..f(a)?.b, c: 1 }"),
        ("let d = { a with b: { a.b with c } }", 27, "{ ..a.b, c }"),
    ] {
        let shown = errors(Entry::Fragment, code);
        let line = format!("1:{column} EXP-23 {differs} `{record}`\n");
        assert!(shown.contains(&line), "{code}\n{shown}");
        assert_eq!(
            shown.lines().count(),
            code.matches("with").count(),
            "{shown}"
        );
    }
    says(
        "{ ...a.b, c: 1 }",
        "1:3 EXP-23 two dots are before the record, not three: write `{ ..a.b, c: 1 }`",
    );
    says(
        "{ c: 1, ..a, d }",
        "1:9 EXP-23 the record that gives the other fields comes first: write `{ ..a, c: 1, d }`",
    );
    says(
        "{ ..a, ..b, c }",
        "1:8 EXP-23 only one record can give the other fields, as in `{ ..a, c }`",
    );
    for code in ["Order { ..a, c: 1 }", "Order { c: 1, ...a }"] {
        let dots = code.find("..").unwrap() + 1;
        let message = "the type is that of the record after `..`, so its name is left out: write \
                       `{ ..a, c: 1 }`";
        says(code, &format!("1:{dots} EXP-23 {message}"));
    }
    says(
        "{ ..a }",
        "1:1 EXP-23 `{ ..a }` changes nothing: write `a`, or the fields that change, as in \
         `{ ..a, name: value }`",
    );
    says(
        "f { ..a, c: 1 }",
        "1:3 EXP-50 a block after a call holds statements; a record as an argument goes in \
         parentheses, as in `f({ ..order, total: 5 })`",
    );
    // What is long or on several lines is not repeated.
    says(
        "{\n  c: {\n    1\n  },\n  ..a\n}",
        "5:3 EXP-23 the record that gives the other fields comes first: write \
         `{ ..a, name: value }`",
    );
}

// [MOD-08], [MOD-09], [GRM-21]
#[test]
fn names_in_another_place_show_the_whole_import() {
    let whole = |column: usize, import: &str| {
        format!(
            "1:{column} MOD-08 the names of an import stand in parentheses after its module: \
             write `{import}`"
        )
    };
    for (code, column, import) in [
        ("import a/b with C, d", 12, "import a/b (C, d)"),
        ("import a/b as e with C", 17, "import a/b (C) as e"),
        ("pub import a/b with C", 16, "pub import a/b (C)"),
        ("import a/b { C, d }", 12, "import a/b (C, d)"),
        ("import a/b.{C}", 11, "import a/b (C)"),
        ("import a/b.C", 11, "import a/b (C)"),
        ("import a/b as e (C)", 17, "import a/b (C) as e"),
        ("pub import a/b { C }", 16, "pub import a/b (C)"),
    ] {
        says(Entry::File, code, &whole(column, import));
    }
    let star = "list the names to import, as in `(Order, confirm)`";
    for (code, column) in [
        ("import a/b (*)", 13),
        ("import a/b with *", 17),
        ("import a/b.*", 12),
        ("import a/b { * }", 14),
    ] {
        says(Entry::File, code, &format!("1:{column} MOD-09 {star}"));
    }
    says(
        Entry::File,
        "import a/b ()",
        "1:13 MOD-08 leave out `()` if no name is imported with the module",
    );
    says(
        Entry::File,
        "import { C } from \"a/b\"",
        "1:8 GRM-21 the names of an import stand in parentheses after its module, as in \
         `import std/time (Time, Duration)`",
    );
}
