//! Documents and their diagnostics.

use serde_json::{Value, json};

use crate::memory::{self, Memory};

const SIZES: &str = "/// How many there are.\npub fn size() -> i32 { 3 }\n";

const MAIN: &str = "import sizes with size

fn apply(f: fn(i32) -> i32) -> i32 { f(1) }

fn twice(x: i32) -> i32 { x * 2 }

fn main() -> Unit {
  let total = apply(twice) + size()
  assert(total > 0)
}
";

fn package() -> Memory {
    Memory::new(&[("src/main.ast", MAIN), ("src/sizes.ast", SIZES)])
}

fn hover(id: i64) -> Value {
    memory::at(id, "textDocument/hover", "src/main.ast", 0, 0)
}

// [PKG-24], [TYP-15]
#[test]
fn errors_have_their_rule_and_the_two_types() {
    let mut host = package();
    let wrong = MAIN.replace(
        "twice(x: i32) -> i32 { x * 2 }",
        "twice(text: String) -> i32 { if text == \"\" { 0 } else { 1 } }",
    );
    let (messages, _) = memory::session(
        &mut host,
        &[
            memory::initialize(&[]),
            memory::open("src/main.ast", &wrong),
        ],
    );
    let published = memory::published(&messages);
    assert_eq!(published.len(), 1, "{messages:#?}");
    let (address, diagnostics) = &published[0];
    assert_eq!(*address, memory::uri("src/main.ast"));
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic["code"], "TYP-15");
    assert_eq!(diagnostic["severity"], 1);
    assert_eq!(diagnostic["source"], "asterion");
    assert_eq!(
        diagnostic["message"],
        "the first parameter of `f` of `apply` should be `i32`, but is `String`\n\
         expected: fn(i32) -> i32\n\
         actual:   fn(String) -> i32"
    );
    assert_eq!(
        diagnostic["range"]["start"],
        json!({ "line": 7, "character": 20 })
    );
}

// [PKG-24]
#[test]
fn a_change_that_breaks_another_file_shows_there_until_it_is_fixed() {
    let mut host = package();
    let broken = SIZES.replace("i32 { 3 }", "String { \"3\" }");
    let messages = [
        memory::initialize(&[]),
        memory::open("src/sizes.ast", SIZES),
        hover(1),
        memory::change("src/sizes.ast", &broken),
        hover(2),
        memory::change("src/sizes.ast", SIZES),
        hover(3),
    ];
    let (messages, _) = memory::session(&mut host, &messages);
    let published = memory::published(&messages);
    let summary: Vec<_> = published
        .iter()
        .map(|(address, diagnostics)| {
            let codes: Vec<_> = diagnostics
                .iter()
                .map(|found| found["code"].clone())
                .collect();
            (address.clone(), codes)
        })
        .collect();
    // `main.ast` is not open, and still gets the error that the change caused, and then none.
    assert_eq!(
        summary,
        [
            (memory::uri("src/main.ast"), vec![json!("TYP-23")]),
            (memory::uri("src/main.ast"), Vec::new()),
        ],
        "{messages:#?}"
    );
}

// [PKG-24]
#[test]
fn changes_in_a_row_are_analyzed_once() {
    let mut host = package();
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", MAIN),
        memory::change("src/main.ast", &MAIN.replace("x * 2", "x * 3")),
        memory::change("src/main.ast", &MAIN.replace("x * 2", "x * \"3\"")),
        memory::change("src/main.ast", &MAIN.replace("x * 2", "x * 4")),
        hover(1),
    ];
    let (messages, _) = memory::session(&mut host, &messages);
    assert_eq!(host.reads, 1);
    assert_eq!(memory::published(&messages), Vec::new());
}

// [PKG-24]
#[test]
fn columns_are_counted_in_the_encoding_that_was_agreed() {
    let text = "fn main() -> Unit {\n  let a = \"é𝄞\"; let _ = a + 1\n}\n";
    let column = |encodings: &[&str]| {
        let mut host = Memory::new(&[("src/main.ast", text)]);
        let (messages, _) = memory::session(
            &mut host,
            &[
                memory::initialize(encodings),
                memory::open("src/main.ast", text),
            ],
        );
        let published = memory::published(&messages);
        published[0].1[0]["range"]["start"]["character"].clone()
    };
    // `é` is one unit of UTF-16 and two bytes, and `𝄞` two units and four bytes.
    assert_eq!(column(&[]), 25);
    assert_eq!(column(&["utf-8"]), 28);
}

// [PKG-24]
#[test]
fn a_file_whose_package_cannot_be_read_says_why() {
    let mut host = package();
    let document = json!({ "uri": "file:///elsewhere/a.ast", "languageId": "asterion", "version": 1, "text": "" });
    let opened = memory::notification("textDocument/didOpen", &json!({ "textDocument": document }));
    let (messages, _) = memory::session(&mut host, &[memory::initialize(&[]), opened]);
    let published = memory::published(&messages);
    assert_eq!(published[0].0, "file:///elsewhere/a.ast");
    assert_eq!(published[0].1[0]["message"], "/elsewhere/a.ast: no package");
}

// [PKG-24]
#[test]
fn closing_the_last_document_of_a_package_removes_its_diagnostics() {
    let mut host = package();
    let wrong = MAIN.replace("x * 2", "x * \"2\"");
    let close = memory::notification(
        "textDocument/didClose",
        &json!({ "textDocument": { "uri": memory::uri("src/main.ast") } }),
    );
    let (messages, _) = memory::session(
        &mut host,
        &[
            memory::initialize(&[]),
            memory::open("src/main.ast", &wrong),
            hover(1),
            close,
        ],
    );
    let published = memory::published(&messages);
    assert_eq!(published.len(), 2, "{messages:#?}");
    assert_eq!(published[1], (memory::uri("src/main.ast"), Vec::new()));
}
