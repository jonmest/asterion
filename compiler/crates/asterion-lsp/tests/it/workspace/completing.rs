//! What completion offers, and what is in the file after a choice.

use serde_json::Value;

use crate::workspace::world::{World, member};

/// What is offered at the marked place.
fn offered(world: &World) -> Vec<Value> {
    let answer = world.ask("textDocument/completion", &world.place());
    answer["result"]["items"].as_array().unwrap().clone()
}

fn labels(items: &[Value]) -> Vec<&str> {
    let labels = items.iter().map(|item| item["label"].as_str().unwrap());
    labels.collect()
}

const REMOTE: &str = "\
import std/net/remote with Api

pub effect Notes {
  fn count() -> i32
} deriving (Remote)

pub fn api() -> Api { Api { path: \"/api\", version: \"1\" } }

pub fn all() -> i32 does Notes { Notes.^count() }
";

// [PKG-24], [PRG-20]
#[test]
fn an_effect_offers_what_can_be_written_after_its_dot() {
    let items = offered(&World::file(REMOTE));
    let labels = labels(&items);
    assert_eq!(labels.first(), Some(&"count"));
    assert!(labels.contains(&"exchange"), "{labels:?}");
    let is_name = |label: &&str| {
        label
            .chars()
            .all(|letter| letter.is_alphanumeric() || letter == '_')
    };
    assert!(labels.iter().all(is_name), "{labels:?}");
}

/// The files after the item called `label` was chosen at the marked place.
fn chosen(world: &World, label: &str) -> World {
    let items = offered(world);
    let item = items.iter().find(|item| item["label"] == label);
    let item = item.unwrap_or_else(|| panic!("no {label} in {:?}", labels(&items)));
    world.chosen(item)
}

/// The text of the only file after a choice, which has to be right.
fn chosen_in(text: &str, label: &str) -> String {
    let changed = chosen(&World::file(text), label);
    changed.is_right();
    changed.module("shop", "main").to_owned()
}

// [PKG-24]
#[test]
fn a_type_brings_its_import() {
    assert_eq!(
        chosen_in(
            "pub fn half(price: Dec^) -> Unit { let _ = price }\n",
            "Decimal"
        ),
        "import std/core/decimal with Decimal\n\npub fn half(price: Decimal) -> Unit { let _ = price }\n"
    );
}

// [PKG-24]
#[test]
fn a_name_joins_the_import_that_is_there() {
    let text = "\
import std/async with Async
import std/core/list
import std/net/http with Http, Response

pub fn ask(request: Req^) -> Response does Http, Async { Http.send(request)? }

pub fn none() -> usize { list.len([1]) }
";
    let changed = chosen(&World::file(text), "Request");
    let main = changed.module("shop", "main");
    assert!(
        main.contains("import std/net/http with Http, Request, Response\n"),
        "{main}"
    );
}

// [PKG-24]
#[test]
fn a_new_import_has_its_place_in_the_order() {
    let text = "\
import std/async with Async
import std/encoding

pub fn wait() -> Unit does Async, Clo^ { let _ = json.parse }
";
    let main = chosen(&World::file(text), "Clock");
    assert!(main.module("shop", "main").starts_with(
        "import std/async with Async\nimport std/encoding\nimport std/time with Clock\n"
    ));
}

// [PKG-24], [ARC-24]
#[test]
fn imports_stay_as_the_formatter_leaves_them() {
    for imports in [
        "import std/net/http/events\n\n",
        "import std/async with Async\nimport std/net/http\n\nimport prices\n\n",
        "import prices\n\n",
        "",
    ] {
        let text = format!("{imports}pub fn wait(clock: Clo^) -> Unit {{ let _ = clock }}\n");
        let prices = member(
            "shop",
            &[],
            &[("main", &text), ("prices", "pub fn one() -> i32 { 1 }\n")],
        );
        let changed = chosen(&World::new(&[prices]), "Clock");
        let main = changed.module("shop", "main");
        assert_eq!(asterion_fmt::format(main).as_deref(), Ok(main));
    }
}

// [PKG-24]
#[test]
fn a_function_of_another_module_is_written_with_the_module() {
    assert_eq!(
        chosen_in(
            "pub fn wait() -> Unit { let _ = normali^ }\n",
            "paths.normalize"
        ),
        "import std/system/paths\n\npub fn wait() -> Unit { let _ = paths.normalize }\n"
    );
    // The module is there already.
    let text = "import std/system/paths as places\n\npub fn wait() -> Unit { let _ = normali^ }\n";
    let changed = chosen_in(text, "places.normalize");
    assert!(
        changed.starts_with("import std/system/paths as places\n\n"),
        "{changed}"
    );
    // The file calls functions of the module without it.
    let text = "import std/system/paths with extension\n\npub fn wait() -> Unit {\n  let _ = extension\n  let _ = normali^\n}\n";
    let changed = chosen_in(text, "normalize");
    assert!(
        changed.starts_with("import std/system/paths with extension, normalize\n"),
        "{changed}"
    );
}

// [PKG-24]
#[test]
fn what_follows_a_name_without_an_import_brings_it() {
    let module = chosen(
        &World::file("pub fn wait() -> Unit { let _ = paths.norm^ }\n"),
        "normalize",
    );
    assert!(
        module
            .module("shop", "main")
            .starts_with("import std/system/paths\n")
    );
    let text = "pub fn read() -> String does Files { Files.read_te^ }\n";
    let effect = chosen(&World::file(text), "read_text");
    assert!(
        effect
            .module("shop", "main")
            .starts_with("import std/system/files with Files\n")
    );
}

// [PKG-24], [EXP-39]
#[test]
fn a_function_of_a_trait_brings_the_trait() {
    let text = "pub fn sent(id: i32) -> Unit { let _ = id.enco^ }\n";
    let main = chosen(&World::file(text), "encode");
    assert!(
        main.module("shop", "main")
            .starts_with("import std/encoding with Encode\n")
    );
}

// [PKG-24]
#[test]
fn names_of_the_package_and_of_the_packages_that_it_uses_are_offered() {
    let main = "pub(pkg) fn total(order: Ord^) -> Unit { let _ = order }\n";
    let world = World::new(&[
        member(
            "shop",
            &["prices"],
            &[
                ("main", main),
                (
                    "domain/order",
                    "pub(pkg) type Order = { id: i32 }\n\ntype OrderKey = { id: i32 }\n",
                ),
            ],
        ),
        member(
            "prices",
            &[],
            &[(
                "lib",
                "pub type OrderPrice = { sum: i32 }\n\npub(pkg) type OrderPart = { sum: i32 }\n",
            )],
        ),
        member(
            "alone",
            &[],
            &[("lib", "pub type OrderList = { sum: i32 }\n")],
        ),
    ]);
    let items = offered(&world);
    let labels = labels(&items);
    let mut new = labels.clone();
    new.retain(|label| label.starts_with("Order") && *label != "Ordering");
    // The nearest first. What is private or not a dependency is not offered.
    assert_eq!(new, ["Order", "OrderPrice"]);
    let order = chosen(&world, "Order");
    order.is_right();
    assert!(
        order
            .module("shop", "main")
            .starts_with("import domain/order with Order\n")
    );
    let price = chosen(&world, "OrderPrice");
    assert!(
        price
            .module("shop", "main")
            .starts_with("import prices with OrderPrice\n")
    );
}

// [PKG-24], [MOD-24]
#[test]
fn a_variable_hides_a_module_of_the_same_name() {
    let text = "pub fn one(json: i32) -> i32 { js^ }\n";
    let items = offered(&World::file(text));
    let all = labels(&items);
    assert_eq!(all.iter().filter(|label| **label == "json").count(), 1);
    assert!(
        !all.iter().any(|label| label.starts_with("json.")),
        "{all:?}"
    );
}

// [PKG-24]
#[test]
fn nothing_is_offered_where_no_name_can_be() {
    for text in [
        "// Dec^\npub fn one() -> i32 { 1 }\n",
        "pub fn one() -> String { \"Dec^\" }\n",
        "pub fn one() -> String { \"^\" }\n",
        "pub fn one() -> Unit { let sec^ = 1 }\n",
    ] {
        assert!(offered(&World::file(text)).is_empty(), "{text}");
    }
    let text = "pub fn one() -> String { \"${Dec^}\" }\n";
    assert!(!offered(&World::file(text)).is_empty());
}
