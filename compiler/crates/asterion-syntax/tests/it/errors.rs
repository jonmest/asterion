//! Which errors are reported, and where.

use std::fmt::Write;

use asterion_diag::Diagnostics;
use asterion_span::SourceFiles;
use asterion_syntax::{Entry, SyntaxKind};

/// Lists the errors as `line:column rule message`.
pub(crate) fn errors(entry: Entry, code: &str) -> String {
    let mut files = SourceFiles::default();
    let file = files.add("main.ast", code);
    let mut diagnostics = Diagnostics::default();
    let mut shown = String::new();
    for error in asterion_syntax::parse_as(entry, code).errors() {
        let place = files[file].line_column(error.range.start());
        diagnostics.error(error.report(file));
        writeln!(
            shown,
            "{}:{} {} {}",
            place.line, place.column, error.rule, error.message
        )
        .unwrap();
    }
    assert_eq!(diagnostics.iter().count(), shown.lines().count());
    shown
}

#[test]
fn one_mistake_gives_one_error() {
    let mistakes = [
        "let x =\n\nlet y = 2",
        "let total = order.\nlet y = 2",
        "f(a b, c)\ng()",
        "f(a, b\ng()",
        "let x = [1, 2\nlet y = 3",
        "if a { b",
        "match x { Some(y) -> y, None => 1 }",
        "let x = a == b == c",
        "let mut (a, b) = t",
        "let f = a || return b",
        "x = f(_ + 1)",
        "(a = b)",
        "let x 5",
        "a b",
        "}",
        "let s = \"abc\nlet y = 2",
        "let s = \"a ${b\"",
        "let x = 5 )\nlet y = 2",
    ];
    let mut shown = String::new();
    for code in mistakes {
        writeln!(shown, "{code}\n>>> {}", errors(Entry::Fragment, code)).unwrap();
    }
    insta::assert_snapshot!(shown);
}

// [ARC-22], [GRM-01], [GRM-21]
#[test]
fn code_of_other_languages_gives_one_error_that_says_how_to_write_it() {
    let mistakes = [
        "assert two() == 2",
        "print \"a\", 1",
        "io.print x",
        "items.map(n => n * 2)",
        "items.fold(0, (a, b) => a + b)",
        "let f = |x: i32| x + 1",
        "items.map(fn(n) => n + 1)",
        "if a { 1 } elif b { 2 } else { 3 }",
        "if a = 1 { 1 }",
        "var x = 1\nx = 2",
        "const y = 2",
        "throw Empty",
        "switch x { case 1: 2 }",
        "let z = await load(1)",
        "let p = new Point(1)",
        "if a { b } c",
        "if a { b } c d e",
        "match x { 1 => 2 2 => 3 _ => 4 }",
        "let x: int = 1",
        "let x = [(1, 450 as i64), (2, -5)]",
        "(a, b) = (b, a)",
    ];
    let mut shown = String::new();
    for code in mistakes {
        writeln!(shown, "{code}\n>>> {}", errors(Entry::Fragment, code)).unwrap();
    }
    let declarations = [
        "fn second(_: i32, b: i32) -> i32 { b }",
        "/// A program.\nimport std/async",
        "def add(a: i32) -> i32 { a }",
        "struct Point { x: i32 }",
        "class Point { x: i32 }",
        "enum Color { Red, Green }",
        "let mut count: i32 = 1",
    ];
    for code in declarations {
        writeln!(shown, "{code}\n>>> {}", errors(Entry::File, code)).unwrap();
    }
    insta::assert_snapshot!(shown);
}

// [ARC-22], [GRM-21]
#[test]
fn signs_of_other_languages_give_one_error_that_says_how_to_write_it() {
    let mistakes = [
        "println!(\"a\", 1)",
        "let v = vec![1, 2]",
        "let a = i32::parse(text)",
        "print(Color::Red)",
        "x := 5",
        "let n, err = load(1)",
        "match x { 1..=9 => 1, _ => 2 }",
        "match x { -5..0 => 1, 'a'..='z' => 2, _ => 3 }",
        // These are right.
        "match x { [1, ..] => 1, _ => 2 }",
        "call(name: 1, other: a.b)",
        "if a != b { c } else { !(d) }",
    ];
    let mut shown = String::new();
    for code in mistakes {
        writeln!(shown, "{code}\n>>> {}", errors(Entry::Fragment, code)).unwrap();
    }
    insta::assert_snapshot!(shown);
}

// [ARC-22], [GRM-13], [GRM-21], [LEX-23]
#[test]
fn operators_and_brackets_of_other_languages_say_what_to_write() {
    let statements = [
        ("if a and b or c { 1 }", 2, "there is no `and`; write `&&`"),
        ("ok or c", 1, "there is no `or`; write `||`"),
        ("let a = not b", 1, "there is no `not`; write `!`"),
        ("if a === b { 1 }", 1, "there is no `===`; write `==`"),
        ("if a <> b { 1 }", 1, "there is no `<>`; write `!=`"),
        ("a !== b", 1, "there is no `!==`; write `!=`"),
        ("i++", 1, "there is no `++`; write `i += 1`"),
        ("for i in a { n.b-- }", 1, "write `n.b -= 1`"),
        (
            "ok &&= b",
            1,
            "there is no `&&=`; write `value = value && ...`",
        ),
        ("a + = 1", 1, "write `+=` without a space in it"),
        ("a ** 2 + 1", 1, "write `value.pow(3)`"),
        (
            "let a = b > 1 ? 2 : 3",
            1,
            "write `if condition { a } else { b }`",
        ),
        ("f(a ?? 2)", 1, "write `value.unwrap_or(other)`"),
        ("for (x in items) { f(x) }", 1, "write `for item in items"),
        ("for (let i = 0; i < 3; i++) { f(i) }", 1, "`for i in 0..n"),
        ("if A { x: 1 } == b { 1 }", 1, "`if (Point { x: 1 }) =="),
        ("let a: Array<i32> = b", 1, "types go in `[ ]`"),
        ("let a = 1 # one", 1, "a comment starts with `//`"),
        ("User { ...u, age: 4 }", 1, "`{ ..u, age: 4 }`"),
        ("let a = User { age: 4, ..b.u }", 1, "`{ ..b.u, age: 4 }`"),
        ("f({ ...u, age: 4 })", 1, "`{ ..u, age: 4 }`"),
    ];
    let declarations = [
        ("fn id<T>(x: T) -> T { x }", 1, "types go in `[ ]`"),
        ("fn f(x: i32): i32 { x }", 1, "goes after `->`"),
        ("type A = { x?: i32 }", 1, "`note: Option[String]`"),
        ("export fn f() -> Unit {}", 1, "write `pub`"),
        ("async fn f() -> Unit {}", 1, "there is no `async`"),
        (
            "import { A } from \"a\"",
            1,
            "as in `import std/time (Time, Duration)`",
        ),
        ("import a with { A }", 1, "write `import a (A)`"),
        ("from a import b", 1, "are imported with `import"),
        (
            "impl Point {\n  fn sum(self) -> i32 { self.x }\n}\nfn f() -> Unit {}",
            1,
            "`fn show(value: Point) -> String`",
        ),
    ];
    let statements = statements.map(|case| (Entry::Fragment, case));
    let declarations = declarations.map(|case| (Entry::File, case));
    for (entry, (code, count, advice)) in statements.into_iter().chain(declarations) {
        let shown = errors(entry, code);
        assert!(shown.contains(advice), "{code}\n{shown}");
        assert_eq!(shown.lines().count(), count, "{code}\n{shown}");
    }
}

// [EXP-19], [GRM-21]
#[test]
fn a_colon_in_a_for_is_before_a_type() {
    let in_missing = "`in` goes before what a loop goes through";
    for (code, advice) in [
        ("for x : items { f(x) }", in_missing),
        ("for x : a.items() { f(x) }", in_missing),
        ("for x: in items { f(x) }", "expected a type, found `in`"),
        ("for x: int in items { f(x) }", "write `i32`"),
        ("for (x: A in items) { f(x) }", "write `for item in items"),
    ] {
        let shown = errors(Entry::Fragment, code);
        assert!(shown.contains(advice), "{code}\n{shown}");
        assert_eq!(shown.lines().count(), 1, "{code}\n{shown}");
    }
    assert_eq!(errors(Entry::Fragment, "for x: a.A in items { f(x) }"), "");
}

// [EFF-19], [EFF-49], [GRM-21]
#[test]
fn a_try_of_other_languages_says_what_to_write() {
    let call = "there is no `try`: the call of a function that can fail gives a `Result`";
    let block = "there is no `try`: `attempt` of the prelude gives one `Result` for a block";
    for (code, column, message) in [
        ("let a = try f()", 9, call),
        ("let a = try f() else { 1 }", 9, call),
        ("match try f() { Ok(a) => a }", 7, call),
        ("(try f()).ok()", 2, call),
        ("try { f() } catch e { g() }", 1, block),
        ("try { f() } catch (e) { g() }", 1, block),
        ("let a = try { f() }", 9, block),
    ] {
        let expected = format!("1:{column} EFF-19 {message}\n");
        assert_eq!(errors(Entry::Fragment, code), expected, "{code}");
    }
    // It is a name like others.
    assert_eq!(errors(Entry::Fragment, "let try = 1\ntry + 1"), "");
}

// [GRM-21], [PRG-04]
#[test]
fn constants_are_written_with_let() {
    let advice = "a value outside of functions is written `let name: Type = value`, and one with \
                  effects is a function without parameters";
    assert_eq!(
        errors(Entry::File, "const base: String = \"x\""),
        format!("1:1 GRM-21 expected a declaration, found `const`: {advice}\n")
    );
    assert_eq!(
        errors(Entry::File, "pub static base: i32 = 1"),
        format!("1:5 GRM-21 expected a declaration, found `static`: {advice}\n")
    );
}

// [MOD-02], [MOD-07], [MOD-09], [LEX-05], [LEX-08], [EFF-04], [GRM-22], [ARC-04]
#[test]
fn files() {
    let mistakes = [
        "let a: i32 = 1\nimport b",
        "import domain/order.*",
        "import domain/order.{Order}",
        "import domain/order (*)",
        "import domain/order (Order confirm)",
        "import domain/order (Order)\n, confirm",
        "import domain/order (",
        "module a { }",
        "pub impl A for B { }",
        "pub\nfn f() -> Unit { }",
        "fn f( -> Unit { }",
        "fn f() -> Unit / Http { }\nfn g() -> Unit does {Http} { }\nfn h(x: fn() -> Unit does A, B) -> Unit { }",
        "fn f(a: string) -> Unit { }",
        "fn f(local a: A) -> Unit { }",
        "trait Into[T] { }",
        "type A = B\n/// nothing follows",
        "fn f() -> Unit {\n  /// not here\n  g()\n}",
        "type A = { a: B\nfn f() -> Unit { }",
        "fn f() -> Unit {\n  g(\n\nfn h() -> Unit { }",
        "effect E { fn f() -> A { } }",
        "x + 1\nfn f() -> Unit { }",
    ];
    let mut shown = String::new();
    for code in mistakes {
        writeln!(shown, "{code}\n>>> {}", errors(Entry::File, code)).unwrap();
    }
    insta::assert_snapshot!(shown);
}

// [GRM-21]
#[test]
fn declarations_after_a_mistake_are_still_found() {
    let code = "fn f() -> Unit {\n  if a {\n    g(1,\n\nfn h() -> Unit { }\n\ntype A = | B\n";
    let kinds: Vec<_> = asterion_syntax::parse(code)
        .syntax()
        .children()
        .map(|node| node.kind())
        .collect();
    assert_eq!(
        kinds,
        [SyntaxKind::Fn, SyntaxKind::Fn, SyntaxKind::TypeDecl]
    );
}

// [TYP-67]
#[test]
fn a_name_for_the_outside_has_one_place_and_quotes() {
    let late = "write `as \"...\"` directly after the name, as in";
    for (code, shown) in [
        (
            "type A = { user_id: u32 as \"userId\" }",
            format!("1:25 TYP-67 {late} `user_id as \"userId\": u32`\n"),
        ),
        (
            "type A = | Paid(i32) as \"paid\"",
            format!("1:22 TYP-67 {late} `Paid as \"paid\" (i32)`\n"),
        ),
        (
            "type A = { user_id as userId: u32 }",
            "1:23 TYP-67 the name after `as` is a text in quotes, as in `user_id as \"userId\": \
             u32`\n"
                .to_owned(),
        ),
    ] {
        assert_eq!(errors(Entry::File, code), shown, "{code}");
    }
}

// [TYP-39], [TYP-67], [TYP-102], [TYP-103], [MOD-21]
#[test]
fn what_a_derived_trait_has_to_know_stands_after_its_function() {
    for derived in [
        "Codec(names: \"camelCase\")",
        "Decode(parse, names: \"camelCase\")",
        "Decode(names, names: \"camelCase\")",
        "Decode(names)",
        "Eq, encoding.Encode(\n    names: \"camelCase\"\n  ), Debug",
        "Codec(tag: \"type\")",
        "Decode(unknown: Ignored)",
        "Codec(tag, unknown: Ignored, names: \"camelCase\", tag: \"kind\")",
        "Codec(\n    tag: \"kind\",\n    names: \"camelCase\",\n  )",
    ] {
        let code = format!("type A = {{ b: u32 }}\n  deriving ({derived})");
        assert_eq!(errors(Entry::File, &code), "", "{code}");
    }
}

// [TYP-39], [TYP-67], [TYP-102], [TYP-103]
#[test]
fn what_a_derived_trait_has_to_know_is_named_once_and_after_its_function() {
    for (derived, shown) in [
        (
            "Codec(names: camelCase)",
            "2:26 TYP-67 the value of `names` is a text in quotes, as in `names: \"camelCase\"`\n",
        ),
        (
            "Codec(tag: kind)",
            "2:24 TYP-102 the value of `tag` is a text in quotes, as in `tag: \"type\"`\n",
        ),
        (
            "Codec(\"camelCase\")",
            "2:19 TYP-39 a text in `Codec(...)` needs a name before it, as in `Codec(tag: \
             \"type\")` or `Codec(names: \"camelCase\")`\n",
        ),
        (
            "Codec(style: \"camelCase\")",
            "2:19 TYP-39 there is no setting `style`; the settings of a trait are `tag: \"type\"`, \
             `names: \"camelCase\"`, and `unknown: Ignored`\n",
        ),
        (
            "Codec(names: \"camelCase\", parse)",
            "2:39 TYP-39 the function that checks the values comes first, as in `Codec(parse, \
             names: \"camelCase\")`\n",
        ),
        (
            "Codec(tag: \"a\", tag: \"b\")",
            "2:29 TYP-39 `tag` is given twice; leave one out\n",
        ),
        (
            "Decode(unknown: Refused)",
            "2:29 TYP-103 the only value of `unknown` is `Ignored`, as in `unknown: Ignored`; \
             without it, a name that the type does not have is an error\n",
        ),
        (
            "Decode(unknown: \"Ignored\")",
            "2:29 TYP-103 write `Ignored` after `unknown:`, as in `unknown: Ignored`\n",
        ),
        (
            "Codec()",
            "2:19 GRM-21 expected a lowercase name, found `)`\n",
        ),
        (
            "Codec(names: \"${a}\")",
            "2:26 GRM-21 this text cannot contain `${ }`: write it without values\n",
        ),
    ] {
        let code = format!("type A = {{ b: u32 }}\n  deriving ({derived})\n\nlet c: i32 = 1");
        assert_eq!(errors(Entry::File, &code), shown, "{code}");
    }
}

// [TYP-101]
#[test]
fn a_name_for_several_traits_has_only_their_names() {
    for code in [
        "trait A = B + C",
        "pub trait A = b.B + C + D\n\ntrait E {}",
        "pub(pkg) trait A =\n  B\n  + C",
    ] {
        assert_eq!(errors(Entry::File, code), "", "{code}");
    }
    let two = "a name for several traits needs at least two of them, as in `trait Codec = Encode + \
               Decode`";
    let functions = "a name for several traits has no functions; a trait that requires others is \
                     written `trait Name: A + B { ... }`";
    for (code, shown) in [
        (
            "trait A = B\n\nfn c() -> Unit {}",
            format!("1:12 TYP-101 {two}\n"),
        ),
        (
            "trait A = B + C { fn d() -> u8 }",
            format!("1:17 TYP-101 {functions}\n"),
        ),
        (
            "trait A: B = C + D",
            "1:12 TYP-101 a name for several traits has no `:`; write all of them after the `=`\n"
                .to_owned(),
        ),
        (
            "trait A[T] = B + C",
            "1:8 TYP-38 traits cannot have type parameters; use an associated type\n".to_owned(),
        ),
        (
            "trait A = B[Item = u8] + C\n\ntrait D = E + F",
            "1:12 TYP-101 a name for several traits cannot say `[Item = ...]`; write that where \
             the name is used, as in `T: Name + Iter[Item = i32]`\n"
                .to_owned(),
        ),
    ] {
        assert_eq!(errors(Entry::File, code), shown, "{code}");
    }
}

// [TYP-80]
#[test]
fn all_other_names_are_taken_at_the_end_of_a_variant() {
    for code in [
        "type A = B | Other as _",
        "type A = B | Other(String) as _ deriving (Decode)",
        "type A =\n  | B\n  | Other(String) as _\n  deriving (Decode)",
        "type A = | Other as _\n\nlet as_ = 1",
        // Which variant has it is checked later.
        "type A = Other(String) as _ | B",
    ] {
        assert_eq!(errors(Entry::File, code), "", "{code}");
    }
    let only = "only a variant can have `as _`, which means every name that no other variant of \
                the type has";
    for (code, shown) in [
        (
            "type A = B | Other as _ (String)",
            "1:25 TYP-80 `as _` comes at the end of the variant, as in `Other(String) as _`\n"
                .to_owned(),
        ),
        ("type A = { b as _: u32 }", format!("1:17 TYP-80 {only}\n")),
        ("type A as _ = B | C", format!("1:11 TYP-80 {only}\n")),
    ] {
        assert_eq!(errors(Entry::File, code), shown, "{code}");
    }
}

// [GRM-12]
#[test]
fn a_closure_as_an_operand_needs_parentheses() {
    let shown = errors(Entry::Fragment, "let a = 1 + fn(x) x");
    assert_eq!(
        shown,
        "1:13 GRM-12 put parentheses around code that starts with `fn`\n"
    );
    assert_eq!(errors(Entry::Fragment, "let a = 1 + (fn(x) x)(2)"), "");
}

// [GRM-21]
#[test]
fn a_closure_with_a_written_result_type_needs_braces() {
    let shown = errors(Entry::Fragment, "fn(x: i32) -> i32 x + 1");
    assert_eq!(
        shown,
        "1:19 GRM-21 a closure with a written result type needs a block in braces, as in `fn(x: T) -> R { ... }`\n"
    );
    assert_eq!(errors(Entry::Fragment, "fn(x: i32) -> i32 { x + 1 }"), "");
}

// [EXP-50], [GRM-23]
#[test]
fn blocks_after_calls_that_are_refused() {
    let mistakes = [
        "f() { a }",
        "f { a } { b }",
        "point { x: 1 }",
        "point { x, y }",
        "x |> f(a) { b }",
        "items[0] { a }",
    ];
    let mut shown = String::new();
    for code in mistakes {
        writeln!(shown, "{code}\n>>> {}", errors(Entry::Fragment, code)).unwrap();
    }
    insta::assert_snapshot!(shown);
}

// [GRM-13]
#[test]
fn a_block_after_a_call_in_a_header_says_what_to_write() {
    let message = "a block after a call cannot be in the header of `if`, `match`, `for`, \
                   `while`, or `handle`, because the first `{` after it starts their body; put \
                   the call in parentheses, as in `match (f(a) { ... }) {`, or give its value a \
                   name with `let` first";
    for code in [
        "match twice { 21 } {\n  _ => 1\n}",
        "match f(a) { b } { _ => 1 }",
        "if ready { b } { c }",
        "while go(x) { b } { c }",
        "for x in list(items) { b } { c }",
        "handle run(a) { b } { return x => x }",
        "match Stock.at(u) { b } { _ => 1 }",
        "if lock.run_now { b } == None { c }",
        "while go(x) { b } != 1 && d { c }",
    ] {
        assert_eq!(
            errors(Entry::Fragment, code),
            format!(
                "1:{} GRM-13 {message}\n",
                code.find(" {").map_or(0, |at| at + 2)
            ),
            "{code}"
        );
    }
    // In parentheses or brackets, and with a body on the next line, the code is valid.
    for code in [
        "match (twice { 21 }) { _ => 1 }",
        "for x in [twice { 1 }] { a }",
        "if ready { b }\n{ c }",
        "while match rounds { 2 => true, _ => false } { a }",
        "for x in match f(a) { _ => items } { b }",
        "while match f(a) { _ => 1 } == 2 { b }",
        "if go(x) { b } else { c } == 1",
    ] {
        assert_eq!(errors(Entry::Fragment, code), "", "{code}");
    }
}

// [GRM-05]
#[test]
fn a_variant_with_content_needs_the_bar_when_it_is_alone() {
    let advice = "a type with only one variant needs a `|` before it, as in `type A = | B(...)`; \
                  without it, `type A = B` makes `A` another name for the type `B`";
    assert_eq!(
        errors(Entry::File, "type A = B(i32)\n"),
        format!("1:10 GRM-05 {advice}\n")
    );
    assert_eq!(
        errors(Entry::File, "type A = B(i32, String)\nfn f() -> Unit { }\n"),
        format!("1:10 GRM-05 {advice}\n")
    );
    assert_eq!(errors(Entry::File, "type A = | B(i32)\n"), "");
    assert_eq!(errors(Entry::File, "type A = (i32, String)\n"), "");
}

/// How a word that cannot be a name is reported.
fn used_word(word: &str, suggestion: &str) -> String {
    format!(
        "`{word}` is a word of the language and cannot be a name: choose another name, such as \
         `{suggestion}`"
    )
}

// [LEX-11]
#[test]
fn keywords_cannot_be_names_in_declarations() {
    let cases = [
        (
            Entry::Fragment,
            "let in = 5",
            format!("1:5 LEX-11 {}\n", used_word("in", "in_value")),
        ),
        (
            Entry::Fragment,
            "let mut for = 5",
            format!("1:9 LEX-11 {}\n", used_word("for", "for_value")),
        ),
        (
            Entry::File,
            "fn f(with: i32) -> i32 { 0 }",
            format!("1:6 LEX-11 {}\n", used_word("with", "with_value")),
        ),
        (
            Entry::File,
            "fn for() -> Unit { }",
            format!("1:4 LEX-11 {}\n", used_word("for", "for_value")),
        ),
        (
            Entry::File,
            "type in = i32",
            format!("1:6 LEX-11 {}\n", used_word("in", "InValue")),
        ),
        (
            Entry::File,
            "fn f[in](x: i32) -> i32 { x }",
            format!("1:6 LEX-11 {}\n", used_word("in", "InValue")),
        ),
    ];
    for (entry, code, expected) in cases {
        assert_eq!(errors(entry, code), expected, "{code}");
    }
}

// [LEX-11]
#[test]
fn keywords_cannot_be_names_in_variants_fields_patterns_imports_and_labels() {
    let cases = [
        (
            Entry::File,
            "type Mode = | mut | Many",
            format!("1:15 LEX-11 {}\n", used_word("mut", "MutValue")),
        ),
        (
            Entry::File,
            "type T = { else: i32 }",
            format!("1:12 LEX-11 {}\n", used_word("else", "else_value")),
        ),
        (
            Entry::Fragment,
            "T { with: 1 }",
            format!("1:5 LEX-11 {}\n", used_word("with", "with_value")),
        ),
        (
            Entry::Fragment,
            "match x { mut => 1 }",
            format!("1:11 LEX-11 {}\n", used_word("mut", "mut_value")),
        ),
        (
            Entry::File,
            "import match",
            format!("1:8 LEX-11 {}\n", used_word("match", "match_value")),
        ),
        (
            Entry::Fragment,
            "f(if: 1)",
            format!("1:3 LEX-11 {}\n", used_word("if", "if_value")),
        ),
    ];
    for (entry, code, expected) in cases {
        assert_eq!(errors(entry, code), expected, "{code}");
    }
}

// [GRM-06]
#[test]
fn a_variable_in_a_clause_is_not_called_resume() {
    let message = "`resume` is a word of the language inside a `handle`: choose another name, such \
                   as `resume_value`";
    for (clause, column) in [
        ("A.b(resume) => 1", 18),
        ("A.b() => { let resume = 1; 2 }", 29),
        ("A.b() => { let mut resume = 1; 2 }", 33),
        ("A.b() => match c { { resume } => 1 }", 35),
        ("A.b() => fn(resume) 1", 26),
    ] {
        let code = format!("handle f() {{ {clause} }}");
        let expected = format!("1:{column} GRM-06 {message}\n");
        assert_eq!(errors(Entry::Fragment, &code), expected, "{code}");
    }
    let field = "handle f() { A.b() => { let { resume: other } = a.resume; g(resume: 1) } }";
    assert_eq!(errors(Entry::Fragment, field), "");
    assert_eq!(errors(Entry::Fragment, "let resume = 1"), "");
}

// [LEX-11]
#[test]
fn a_keyword_reported_as_a_name_is_used_as_that_name_afterwards() {
    assert_eq!(
        errors(Entry::Fragment, "let in = 5\nkept + 1"),
        format!("1:5 LEX-11 {}\n", used_word("in", "in_value"))
    );
    assert_eq!(
        errors(Entry::File, "fn f(with: i32) -> i32 { with }"),
        format!("1:6 LEX-11 {}\n", used_word("with", "with_value"))
    );
    assert_eq!(
        errors(Entry::File, "fn for() -> Unit { for() }"),
        format!("1:4 LEX-11 {}\n", used_word("for", "for_value"))
    );
}

// [GRM-19]
#[test]
fn three_dots_are_read_as_two() {
    let named = |name: &str| format!("write the rest with two dots, as in `..{name}`");
    let bare = "write `..` with two dots, not three";
    let cases = [
        (
            "[first, ...tail]",
            format!("1:9 GRM-19 {}\n", named("tail")),
        ),
        ("[0, ...rest]", format!("1:5 GRM-19 {}\n", named("rest"))),
        ("let r = 0...3", format!("1:10 GRM-19 {bare}\n")),
        (
            "match x { { id, ... } => id }",
            format!("1:17 GRM-19 {bare}\n"),
        ),
        (
            "match x { [a, ...tail] => a, _ => 0 }",
            format!("1:15 GRM-19 {}\n", named("tail")),
        ),
    ];
    for (code, expected) in cases {
        assert_eq!(errors(Entry::Fragment, code), expected, "{code}");
    }
}

// [GRM-19]
#[test]
fn the_rest_of_an_array_before_other_elements_says_how_an_array_gets_one_more() {
    let message = "`..` has to come last in an array; to add an element at the end, write \
                   `items.push(item)`";
    let expected = format!("1:8 GRM-19 {message}\n");
    assert_eq!(errors(Entry::Fragment, "[..rest, 1]"), expected);
}

// [EXP-26], [MOD-22], [GRM-21]
#[test]
fn only_a_function_with_a_body_has_equals() {
    let cases = [
        (
            "effect Log {\n  fn write(entry: String) -> Unit = ()\n}",
            "2:35 GRM-21 this function is only declared here, so leave out its body: an operation \
             of an effect gets its code from a handler, and an `extern` function from JavaScript \
             or C\n",
        ),
        (
            "extern \"js\" from \"./a.js\" {\n  fn now() -> i64 does Io = 1\n}",
            "2:27 GRM-21 this function is only declared here, so leave out its body: an operation \
             of an effect gets its code from a handler, and an `extern` function from JavaScript \
             or C\n",
        ),
        (
            "test \"a\" = assert(true)",
            "1:10 MOD-22 a test has a block, as in `test \"name\" { ... }`, and no `=`\n",
        ),
        (
            "fn f() -> i32 =\nfn g() -> i32 = 1",
            "1:16 GRM-21 expected an expression before the end of the line\n",
        ),
        (
            "fn f() -> i32\n  = 1",
            "1:14 GRM-21 expected `{` before the end of the line\n",
        ),
    ];
    for (code, expected) in cases {
        assert_eq!(errors(Entry::File, code), expected, "{code}");
    }
}

// [EXP-26]
#[test]
fn an_assignment_after_equals_needs_a_block() {
    let code = "fn bump(counter: Counter) -> Unit = counter.count = 1";
    let expected = "1:51 EXP-26 the body after `=` is one expression, and an assignment is a \
                    statement; write the body in `{ }`\n";
    assert_eq!(errors(Entry::File, code), expected);
}

// [MOD-21]
#[test]
fn several_names_after_decode_on_a_type_are_one_function() {
    let code = "type Thing = { x: i32 }\n  deriving (Decode(a, b))";
    let expected = "2:23 MOD-21 `Decode( )` on a type takes the one function that checks the \
                    value\n";
    assert_eq!(errors(Entry::File, code), expected);
    let codec = "opaque type Thing = i32\n  deriving (Codec(a, b))";
    assert_eq!(errors(Entry::File, codec), expected.replace("2:23", "2:22"));
}

// [GRM-21]
#[test]
fn a_record_without_its_type_name_says_to_write_one() {
    let code = "let p = { x: 1 }";
    let expected = "1:9 GRM-21 a record starts with the name of its type, as in `Point { x: 1 }`\n";
    assert_eq!(errors(Entry::Fragment, code), expected);
}

// [EXP-54], [GRM-10]
#[test]
fn an_assignment_in_an_expression_gives_one_error() {
    let inside = "an assignment has no value: write it on a line of its own";
    for code in [
        "let a = b += 1",
        "let a = b = 1",
        "a = b = 1",
        "a += b -= 1",
        "f(a += 1)",
        "[a *= 2]",
        "if a += 1 { b }",
    ] {
        let found = errors(Entry::Fragment, code);
        assert_eq!(found.lines().count(), 1, "{code}\n{found}");
        assert!(found.contains(inside), "{code}\n{found}");
    }
    let other = "only variables and their fields and elements can be assigned";
    assert!(errors(Entry::Fragment, "f() += 1").contains(other));
}

// [MOD-22]
#[test]
fn a_test_with_does_says_to_handle_effects_inside_its_block() {
    let code = "test \"x\" does Fail[String] { () }";
    let expected = "1:10 MOD-22 a test has a block, as in `test \"name\" { ... }`, and no \
                    `does`; handle its effects in the block\n";
    assert_eq!(errors(Entry::File, code), expected);
}

// [GRM-21]
#[test]
fn a_format_in_a_text_names_the_functions_for_it() {
    for code in ["\"${share:.2} %\"", "\"${name:>8}\"", "\"${count:05}\""] {
        let found = errors(Entry::Fragment, code);
        assert_eq!(found.lines().count(), 1, "{code}\n{found}");
        assert!(found.contains("${value.to_fixed(2)}"), "{code}\n{found}");
        assert!(
            found.contains(".pad_start(8, fill: ' ')"),
            "{code}\n{found}"
        );
    }
}

// [LEX-26]
#[test]
fn signs_that_turn_text_around_are_an_error_everywhere() {
    let says = |number: &str| {
        let escape = number.to_lowercase();
        format!(
            "LEX-26 U+{number} turns the direction of the text after it around, so code looks \
             different from what it does: leave it out, or write `\\u{{{escape}}}` in a string\n"
        )
    };
    let code = "/// Doc \u{202e} here.\n\
                fn f() -> Unit {\n  \
                // } if is_admin { \u{2066} only for admins\n  \
                /* a \u{2069} */\n  \
                let a = \"b\u{202a}${\"c\u{202b}\"}\"\n  \
                let d = '\u{202c}'\n  \
                let e = sql\"f\u{202d}\"\n  \
                let g = \"\"\"\n    h\u{2067}\n    \"\"\"\n  \
                f()\u{2068}\n\
                }\n";
    let places = [
        ("1:9", "202E"),
        ("3:22", "2066"),
        ("4:8", "2069"),
        ("5:13", "202A"),
        ("5:18", "202B"),
        ("6:12", "202C"),
        ("7:16", "202D"),
        ("9:6", "2067"),
        ("11:6", "2068"),
    ];
    let expected = places.map(|(place, number)| format!("{place} {}", says(number)));
    assert_eq!(errors(Entry::File, code), expected.concat());

    // Only where an escape has a meaning can an editor put it there.
    let parsed = asterion_syntax::parse(code);
    let fixes = parsed
        .errors()
        .iter()
        .filter_map(|error| error.fix.as_ref());
    let fixes: Vec<_> = fixes.map(|fix| fix.text.as_str()).collect();
    assert_eq!(fixes, ["\\u{202a}", "\\u{202b}", "\\u{202c}", "\\u{202d}"]);
}

// [LEX-26]
#[test]
fn text_from_right_to_left_needs_no_such_sign() {
    let code = "// \u{5e9}\u{5dc}\u{5d5}\u{5dd}, and \u{645}\u{631}\u{62d}\u{628}\u{627}\u{200f}!\n\
                let a: String = \"\u{5e9}\u{5dc}\u{5d5}\u{5dd} C++\u{200e} \u{61c}(1) \\u{202e}\"\n";
    assert_eq!(errors(Entry::File, code), "");
}

// [EXP-67], [GRM-01]
#[test]
fn names_of_fields_that_are_wrong() {
    let mistakes = [
        "f(.)",
        "f(.Paid)",
        "f(.pool.Size)",
        "f(.5)",
        "f(.0)",
        "f(.a.)",
        "f(.type_, .match)",
        "f(.\n  submit(a))",
        ".a b",
        // These are right.
        "f(.a, b: .c.d)",
        "a\n  .b",
    ];
    let mut shown = String::new();
    for code in mistakes {
        writeln!(shown, "{code}\n>>> {}", errors(Entry::Fragment, code)).unwrap();
    }
    insta::assert_snapshot!(shown);
}

// [TYP-24], [PRG-25]
#[test]
fn nothing_can_be_derived_for_an_effect() {
    for derived in ["(Remote)", "(Remote(list, stats))", "(Eq, Debug)", "Remote"] {
        let code =
            format!("effect Notes {{ fn list() -> u8 }} deriving {derived}\nfn a() -> u8 {{ 1 }}");
        let shown = errors(Entry::File, &code);
        assert!(
            shown.starts_with(
                "1:34 TYP-24 an effect cannot have `deriving`: if another program handles the effect, write \
                 `let api: Api = remote.api(\"/api/notes\", version: \"1\")` below it and run \
                 `asterion api write`\n"
            ),
            "{shown}"
        );
        assert_eq!(shown.lines().count(), 1, "{shown}");
    }
}
