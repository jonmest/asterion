//! The packages that use a changed one are checked after it.

use serde_json::{Value, json};

use crate::memory;
use crate::workspace::world::{World, member};

const API: &str = "pub fn total(a: i32, b: i32) -> i32 { a + b }\n";
const SHOP: &str = "import prices with total\n\npub fn sum() -> i32 { total(1, 2) }\n";

const API_FILE: &str = "/work/prices/src/lib.ast";
const SHOP_FILE: &str = "/work/shop/src/lib.ast";

fn world() -> World {
    World::new(&[
        member("prices", &[], &[("lib", API)]),
        member("shop", &["prices"], &[("lib", SHOP)]),
        member("alone", &[], &[("lib", "pub fn one() -> i32 { 1 }\n")]),
    ])
}

fn change(path: &str, text: &str) -> Value {
    let params = json!({
        "textDocument": { "uri": format!("file://{path}"), "version": 2 },
        "contentChanges": [{ "text": text }],
    });
    memory::notification("textDocument/didChange", &params)
}

fn with_path(method: &str, path: &str) -> Value {
    memory::notification(
        method,
        &json!({ "textDocument": { "uri": format!("file://{path}") } }),
    )
}

/// A question, so that what comes before it is analyzed.
fn look(path: &str) -> Value {
    let params = json!({ "textDocument": { "uri": format!("file://{path}") } });
    memory::request(1, "textDocument/documentSymbol", &params)
}

/// The messages about a file, one list for each time that they were sent.
fn about(messages: &[Value], path: &str) -> Vec<Vec<String>> {
    let published = memory::published(messages).into_iter();
    let own = published.filter(|(uri, _)| *uri == format!("file://{path}"));
    let texts = own.map(|(_, diagnostics)| {
        let texts = diagnostics.iter().map(|one| one["message"].as_str());
        texts.map(|text| text.unwrap().to_owned()).collect()
    });
    texts.collect()
}

// [PKG-24]
#[test]
fn errors_in_packages_that_use_the_changed_one_are_shown() {
    let world = world();
    let one = "pub fn total(a: i32) -> i32 { a }\n";
    for is_open in [true, false] {
        let mut messages = vec![world.open(API_FILE)];
        messages.extend(is_open.then(|| world.open(SHOP_FILE)));
        messages.extend([look(API_FILE), change(API_FILE, one)]);
        let said = world.session(&messages);
        let shop = about(&said, SHOP_FILE);
        assert!(
            shop.last().is_some_and(|last| last[0].contains("total")),
            "{said:#?}"
        );
        assert!(about(&said, "/work/alone/src/lib.ast").is_empty());
    }
}

// [PKG-24]
#[test]
fn errors_elsewhere_go_away_with_their_reason() {
    let world = world();
    let one = "pub fn total(a: i32) -> i32 { a }\n";
    let start = [world.open(API_FILE), look(API_FILE), change(API_FILE, one)];
    let shown = [with_path("textDocument/didSave", API_FILE), look(API_FILE)];
    let mut fixed = start.to_vec();
    fixed.extend([look(API_FILE), change(API_FILE, API)]);
    let said = world.session(&fixed);
    assert_eq!(about(&said, SHOP_FILE).last(), None, "nobody waited for it");
    // The editor is slow: the package is checked before the next message comes.
    let mut closed = start.to_vec();
    closed.extend(shown);
    let said = world.session(&closed);
    assert!(!about(&said, SHOP_FILE).last().unwrap().is_empty());
}

// [PKG-24]
#[test]
fn a_change_inside_of_a_function_checks_nothing_else() {
    let world = world();
    let inside = "pub fn total(a: i32, b: i32) -> i32 { b + a }\n";
    let said = world.session(&[
        world.open(API_FILE),
        look(API_FILE),
        change(API_FILE, inside),
    ]);
    assert!(about(&said, SHOP_FILE).is_empty(), "{said:#?}");
}
