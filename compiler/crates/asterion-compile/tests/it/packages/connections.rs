//! What `asterion api write` makes from an effect with an `api`, the effects that it makes nothing from,
//! and the error for a file that is old.

use std::fmt::Write;
use std::ops::Range;

use asterion_compile::{Compilation, Dependency, Origin, Package, Source, Used};
use asterion_diag::{Diagnostic, Location};
use insta::assert_snapshot;

use crate::program;

/// A file with `effect` and the usual `api`.
fn stock(effect: &str) -> String {
    let feed = if effect.contains("Feed[") {
        ", Feed"
    } else {
        ""
    };
    format!(
        "import std/net/remote (Api, CallProblem{feed})\n\n{effect}\n\n\
         pub(pkg) let api: Api = remote.api(\"/api/stock\", version: \"1\", reads: [\"left\"])\n"
    )
}

const LEFT: &str = "fn left(item: String) -> u32 does Fail[CallProblem]";
const TAKE: &str =
    "fn take(item: String, count: u32) -> Result[u32, String] does Fail[CallProblem]";

fn effect(operations: &[&str]) -> String {
    let operations = operations.join("\n  ");
    format!("pub(pkg) effect Stock {{\n  {operations}\n}}")
}

fn package(modules: &[(&str, &str)]) -> Package {
    let sources = modules.iter().map(|(module, text)| Source {
        path: format!("src/{module}.ast"),
        module: (*module).to_owned(),
        text: (*text).to_owned(),
        origin: Origin::Source,
    });
    Package {
        name: Some("stock_api".to_owned()),
        sources: sources.collect(),
        ..Package::default()
    }
}

/// The text of the file that is made for `text`, the module `stock`.
fn made(text: &str) -> String {
    let compilation = asterion_compile::connections(package(&[("stock", text)]));
    let [connection] = &compilation.connections[..] else {
        panic!("{:?}", compilation.diagnostics);
    };
    connection.text.clone()
}

/// A message with the code that it points at, and its advice.
fn shown(compilation: &Compilation, diagnostic: &Diagnostic) -> String {
    let report = diagnostic.report();
    let span = match report.location() {
        Location::Text(span) => span,
        Location::Node(anchor) => compilation.find(anchor).unwrap(),
    };
    let file = &compilation.files[span.file];
    let code = file.text().get(Range::<usize>::from(span.range)).unwrap();
    let rule = report.rule().map(|rule| rule.to_string());
    let mut text = format!(
        "{} {}[{}] {}\n  at `{}`\n",
        file.path(),
        diagnostic.severity(),
        rule.unwrap_or_default(),
        report.message(),
        code.lines().next().unwrap_or_default()
    );
    for hint in report.hints() {
        writeln!(text, "  help: {}", hint.message).unwrap();
    }
    text
}

fn all(compilation: &Compilation) -> String {
    let shown = |diagnostic| shown(compilation, diagnostic);
    compilation.diagnostics.iter().map(shown).collect()
}

// [PRG-25]
#[test]
fn an_effect_that_no_other_program_can_answer_is_reported_at_the_operation() {
    let of = |operation: &str| stock(&effect(&[LEFT, operation]));
    let two = format!(
        "{}\n\npub(pkg) effect Orders {{\n  {TAKE}\n}}",
        effect(&[LEFT])
    );
    let cases = [
        of("fn take(item: String) -> u32"),
        of("fn clear()"),
        of("fn take(item: String) -> u32 does Fail[String]"),
        of("fn take(item: String) -> u32 does Fail[CallProblem], Console"),
        of("fn take(item: local String) -> u32 does Fail[CallProblem]"),
        of("fn take(change: fn(u32) -> u32) -> u32 does Fail[CallProblem]"),
        of("fn take(items: Feed[String]) -> u32 does Fail[CallProblem]"),
        of("fn all() -> Result[Feed[u32], String] does Fail[CallProblem]"),
        of("fn take[T](item: T) -> u32 does Fail[CallProblem]"),
        stock(&effect(&[TAKE])),
        stock(&two),
        stock("pub(pkg) type Stock = { left: u32 }"),
        stock(&effect(&[LEFT])).replace("\"/api/stock\"", "path()"),
        stock(&effect(&[LEFT])).replace("version: \"1\", ", ""),
    ];
    let mut report = String::new();
    for case in &cases {
        let compilation = asterion_compile::connections(package(&[("stock", case)]));
        assert!(compilation.connections.is_empty(), "{case}");
        writeln!(report, "{}\n{}", case.trim_end(), all(&compilation)).unwrap();
    }
    assert_snapshot!(report);
}

// [PRG-25]
#[test]
fn the_effect_has_a_file_of_its_own() {
    let text = stock(&effect(&[LEFT]));
    let of = |module: &str| {
        let compilation = asterion_compile::connections(package(&[(module, &text)]));
        all(&compilation)
    };
    assert_snapshot!([of("lib"), of("shop/lib"), of("main"), of("remote")].join("\n"));
    assert_eq!(of("shop/stock"), "");
}

// [PRG-25]
#[test]
fn a_file_without_an_api_or_with_a_mistake_elsewhere_changes_nothing() {
    let plain = "effect Stock { fn left() -> u32 }\n";
    let compilation = asterion_compile::connections(package(&[("stock", plain)]));
    assert!(compilation.connections.is_empty() && compilation.diagnostics.is_empty());
    // The code need not be right: only the effect is read.
    let text = stock(&effect(&[LEFT]));
    let wrong = format!("{text}\nfn broken() -> Missing {{ 1 + \"a\" }}\n");
    assert_eq!(made(&wrong), made(&text));
}

/// The problems of a package whose effect has the operations `now`, with the file that was made when it
/// had those `before`.
fn old(before: &[&str], now: &[&str]) -> String {
    let made = made(&stock(&effect(before)));
    checked(&stock(&effect(now)), &made)
}

fn checked(stock: &str, made: &str) -> String {
    let modules = [("stock", stock), ("stock_remote", made)];
    all(&program::compile_packages(vec![package(&modules)]))
}

// [PRG-27]
#[test]
fn a_file_that_is_out_of_date_is_one_error() {
    let number = TAKE.replace("count: u32", "number: i64");
    let more = TAKE.replace("count: u32", "count: u32, discount: u32");
    let less = TAKE.replace(", count: u32", "");
    let plain = TAKE.replace("Result[u32, String]", "u32");
    let cases = [
        old(&[LEFT, TAKE], &[LEFT, &number]),
        old(&[LEFT, TAKE], &[LEFT, &more]),
        old(&[LEFT, TAKE], &[LEFT, &less]),
        old(&[LEFT, TAKE], &[LEFT, &plain]),
        old(&[LEFT], &[LEFT, TAKE]),
        old(&[LEFT, TAKE], &[LEFT]),
        old(&[LEFT, TAKE], &[TAKE, LEFT]),
    ];
    assert_snapshot!(cases.join("\n"));
}

// [PRG-27]
#[test]
fn a_file_is_compared_by_what_it_says_and_not_by_its_lines() {
    let stock = stock(&effect(&[LEFT, TAKE]));
    let made = made(&stock);
    assert_eq!(checked(&stock, &made), "");
    let loose = made.replace("(address: String, ", "(\n  address: String,\n  ");
    assert_eq!(checked(&stock, &loose), "");
    let changed = [
        made.replace("\"left\" =>", "\"take\" =>"),
        made.replace("has 30 seconds", "has 10 seconds"),
    ];
    for text in changed {
        assert_ne!(text, made);
        let found = checked(&stock, &text);
        assert!(
            found.contains("is not what `asterion api write` writes"),
            "{found}"
        );
    }
    // A file that a person wrote is no matter of the command.
    let own = made.lines().skip(1).collect::<Vec<_>>().join("\n");
    assert_eq!(checked(&stock, &own.replace("has 30 seconds", "waits")), "");
}

// [PRG-27]
#[test]
fn a_file_whose_effect_is_gone_or_wrong_says_so() {
    let text = stock(&effect(&[LEFT]));
    let made = made(&text);
    let gone = checked("pub(pkg) fn nothing() -> i32 { 1 }\n", &made);
    let wrong = checked(&text.replace(" does Fail[CallProblem]", ""), &made);
    let removed = all(&program::compile_packages(vec![package(&[(
        "stock_remote",
        &made,
    )])]));
    assert_snapshot!([gone, removed, wrong].join("\n"));
}

// [PRG-20], [PRG-27]
#[test]
fn a_type_that_cannot_be_sent_is_reported_at_the_effect_and_not_in_the_file() {
    let operation = "fn keep(note: Note) -> Note does Fail[CallProblem]";
    let text = format!(
        "{}\ntype Note = {{ id: u32 }}\n",
        stock(&effect(&[LEFT, operation]))
    );
    let found = checked(
        &text.replace("type Note", "pub(pkg) type Note"),
        &made(&text),
    );
    assert_eq!(found.matches("error[").count(), 1, "{found}");
    assert!(
        found.starts_with(
            "src/stock.ast error[PRG-20] `Note` cannot be sent in a call of `Stock`: it does not \
             implement `Encode` and `Decode`"
        ),
        "{found}"
    );
}

// [PRG-27]
#[test]
fn a_package_that_came_from_elsewhere_is_not_compared() {
    let text = stock(&effect(&[LEFT]));
    let changed = made(&text).replace("has 30 seconds", "has 10 seconds");
    let mut other = package(&[("stock", &text), ("stock_remote", &changed)]);
    let main = package(&[("main", "fn main() {}\n")]);
    other.is_fetched = true;
    let found = program::compile_packages(vec![main.clone(), other.clone()]);
    assert_eq!(all(&found), "");
    other.is_fetched = false;
    let found = program::compile_packages(vec![main, other]);
    assert!(all(&found).contains("run `asterion api write`"));
}

// [PRG-25]
#[test]
fn an_import_of_a_file_that_was_not_made_yet_says_how_it_is_made() {
    let text = stock(&effect(&[LEFT]));
    let index = "pub import stock (Stock)\npub import stock_remote (answer, at)\n";
    let modules = [("lib", index), ("stock", &text)];
    let found = program::compile_packages(vec![package(&modules)]);
    assert_eq!(
        all(&found),
        "src/lib.ast error[MOD-08] there is no module `stock_remote`\n  \
         at `pub import stock_remote (answer, at)`\n  \
         help: run `asterion api write`, which writes it from `stock.ast`\n"
    );
}

/// The problems of a program that uses the package of `stock`, which came from elsewhere, with the file that is made for it.
fn used_by(main: &str) -> String {
    let text = stock(&effect(&[LEFT, TAKE]));
    let made = made(&text);
    let index = "pub import stock (Stock)\npub import stock_remote (answer, at)\n";
    let mut api = package(&[("lib", index), ("stock", &text), ("stock_remote", &made)]);
    api.is_fetched = true;
    let mut program = package(&[("main", main)]);
    program.name = Some("shop".to_owned());
    program.dependencies = vec![Dependency {
        name: "stock_api".to_owned(),
        package: 1,
        used: Used::Everywhere,
    }];
    all(&program::compile_packages(vec![program, api]))
}

// [TYP-65], [PRG-20]
#[test]
fn what_comes_through_the_file_of_another_package_is_from_outside() {
    let service = "import std/net/http (Route)\nimport std/observe/log\n\nimport stock_api (Stock)\n\n\
                   fn shelf[T, E](body: fn() -> T does (Stock, E)) -> T does E {\n  \
                     handle body() {\n    \
                       Stock.left(item) => resume(Ok(if item == \"\" { 0 } else { 100 }))\n    \
                       Stock.take(_, count) => resume(Ok(Ok(100u32 / count)))\n  \
                     }\n\
                   }\n\n\
                   fn main() {\n  \
                     with log.to_standard_error\n  \
                     with shelf\n  \
                     http.serve(\"127.0.0.1:8080\", [Route.all(stock_api.answer)])?\n\
                   }\n";
    let caller = "import stock_api (Stock)\n\n\
                  fn main() {\n  \
                    with stock_api.at(\"http://127.0.0.1:8080\")\n  \
                    print_line(\"${100u32 / Stock.left(\"tea\")?}\")\n\
                  }\n";
    let found = used_by(service);
    assert_eq!(
        found,
        "src/main.ast warning[TYP-65] a request can cause a panic here\n  at `100u32 / count`\n"
    );
    let found = used_by(caller);
    assert_eq!(
        found,
        "src/main.ast warning[TYP-65] the answer of another server can stop the program here\n  \
             at `100u32 / Stock.left(\"tea\")?`\n"
    );
}
