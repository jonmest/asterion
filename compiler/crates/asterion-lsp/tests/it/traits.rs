//! What the editor knows about names for several traits (TYP-101), and about what stands after a trait
//! in `deriving` (TYP-67).

use serde_json::{Value, json};

use crate::memory::{self, Memory};

const MAIN: &str = "import std/encoding (Codec)
import traits (Kept)

type Order = { order_id: i32 } deriving (Kept(names: \"camelCase\"))

fn same[T: Kept](one: T) -> Bool { one == one }

fn text[T: Codec](one: T) -> String { one.encode().debug() }

fn main() -> Unit {
  let order = Order { order_id: 1 }
  echo (same(order), text(order))
}
";

const TRAITS: &str = "import std/encoding (Codec)

/// What the shop keeps.
pub trait Kept = Codec + Eq

type Other = { b: u8 } deriving (Kept)
";

/// The answers to requests about the two files.
fn answers(requests: &[Value]) -> Vec<Value> {
    let files = [("src/main.ast", MAIN), ("src/traits.ast", TRAITS)];
    let mut messages = vec![
        memory::initialize(&[]),
        memory::open("src/main.ast", MAIN),
        memory::open("src/traits.ast", TRAITS),
    ];
    messages.extend_from_slice(requests);
    memory::session(&mut Memory::new(&files), &messages).0
}

// [PKG-24], [TYP-101]
#[test]
fn a_name_for_several_traits_is_shown_and_found_where_it_is_used() {
    let places = [
        // After `deriving`, as a bound, in an import, and in its own file.
        ("src/main.ast", 3, 42),
        ("src/main.ast", 5, 12),
        ("src/main.ast", 1, 16),
        ("src/traits.ast", 3, 11),
        ("src/traits.ast", 5, 34),
    ];
    let mut requests = Vec::new();
    for (id, (path, line, character)) in (1..).zip(places) {
        let at = |id, method| memory::at(id, method, path, line, character);
        requests.push(at(id, "textDocument/hover"));
        requests.push(at(id + 100, "textDocument/definition"));
    }
    let answers = answers(&requests);
    for (id, place) in (1..).zip(places) {
        let hover = &memory::answer(&answers, id)["result"]["contents"]["value"];
        let hover = hover.as_str().unwrap_or_else(|| panic!("{place:?}"));
        assert!(
            hover.contains("pub trait Kept = Codec + Eq") && hover.contains("What the shop keeps."),
            "{place:?}: {hover}"
        );
        let found = &memory::answer(&answers, id + 100)["result"];
        assert_eq!(found["uri"], memory::uri("src/traits.ast"), "{place:?}");
        let start = json!({ "line": 3, "character": 10 });
        assert_eq!(found["range"]["start"], start, "{place:?}");
    }
}

// [PKG-24], [TYP-39]
#[test]
fn codec_leads_into_the_library() {
    let text = "import std/encoding (Codec, Decode)\n\
                type A = { b: u8 } deriving (Eq, Codec(names: \"camelCase\"), Decode)\n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        memory::at(1, "textDocument/hover", "src/main.ast", 1, 35),
        memory::at(2, "textDocument/definition", "src/main.ast", 1, 35),
        memory::at(3, "textDocument/hover", "src/main.ast", 1, 62),
    ];
    let mut package = Memory::new(&[("src/main.ast", text)]);
    let (found, _) = memory::session(&mut package, &messages);
    let hover = |id| memory::answer(&found, id)["result"]["contents"]["value"].to_string();
    assert!(
        hover(1).contains("trait Codec = Encode + Decode"),
        "{}",
        hover(1)
    );
    assert!(hover(3).contains("trait Decode"), "{}", hover(3));
    let place = memory::answer(&found, 2)["result"]["uri"].to_string();
    assert!(place.contains("/encoding/value.ast"), "{place}");

    let imported = answers(&[
        memory::at(1, "textDocument/hover", "src/main.ast", 7, 12),
        memory::at(2, "textDocument/hover", "src/traits.ast", 3, 18),
        // The function of a trait that `Codec` stands for.
        memory::at(3, "textDocument/hover", "src/main.ast", 7, 43),
    ]);
    for id in [1, 2] {
        let hover = memory::answer(&imported, id)["result"]["contents"]["value"].to_string();
        assert!(hover.contains("trait Codec = Encode + Decode"), "{hover}");
    }
    let encode = memory::answer(&imported, 3)["result"]["contents"]["value"].to_string();
    assert!(encode.contains("fn encode(self) -> Value"), "{encode}");
}

// [PKG-24], [TYP-101]
#[test]
fn a_name_for_several_traits_can_be_renamed() {
    let parameters = json!({
        "textDocument": { "uri": memory::uri("src/traits.ast") },
        "position": { "line": 3, "character": 11 },
        "newName": "Stored",
    });
    let answers = answers(&[memory::request(1, "textDocument/rename", &parameters)]);
    let changes = &memory::answer(&answers, 1)["result"]["changes"];
    let lines = |path: &str| {
        let edits = changes[memory::uri(path)].as_array().unwrap().iter();
        let lines = edits.map(|edit| edit["range"]["start"]["line"].as_u64().unwrap());
        let mut lines: Vec<_> = lines.collect();
        lines.sort_unstable();
        lines
    };
    assert_eq!(lines("src/main.ast"), [1, 3, 5], "{changes}");
    assert_eq!(lines("src/traits.ast"), [3, 5], "{changes}");
}

/// The labels that completion offers at the end of `text`, and whether each needs an import.
fn offered(text: &str) -> Vec<(String, bool)> {
    let line = u32::try_from(text.lines().count() - 1).unwrap();
    let last = text.lines().last().unwrap();
    let character = u32::try_from(last.len()).unwrap();
    let before = "fn main() -> Unit {}\n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", before),
        memory::change("src/main.ast", text),
        memory::at(
            1,
            "textDocument/completion",
            "src/main.ast",
            line,
            character,
        ),
    ];
    let mut package = Memory::new(&[("src/main.ast", before)]);
    let (answers, _) = memory::session(&mut package, &messages);
    let items = &memory::answer(&answers, 1)["result"]["items"];
    let items = items.as_array().unwrap().iter();
    let items = items.map(|item| {
        let label = item["label"].as_str().unwrap().to_owned();
        (label, !item["additionalTextEdits"].is_null())
    });
    items.collect()
}

// [PKG-24], [TYP-39]
#[test]
fn completion_offers_codec_with_its_import_as_a_bound_and_after_deriving() {
    let codec = |needs_import| ("Codec".to_owned(), needs_import);
    for text in [
        "fn f[T: Cod",
        "type A = { b: u8 } deriving (Cod",
        "type A = { b: u8 }\n  deriving (Eq, Debug, Cod",
    ] {
        let found = offered(&format!("fn main() -> Unit {{}}\n\n{text}"));
        assert!(found.contains(&codec(true)), "{text}: {found:?}");
        let imported = format!("import std/encoding (Codec)\n\nfn main() -> Unit {{}}\n\n{text}");
        let found = offered(&imported);
        assert!(found.contains(&codec(false)), "{text}: {found:?}");
        assert!(!found.contains(&codec(true)), "{text}: {found:?}");
    }
}

// [TYP-102], [TYP-103], [TYP-67]
#[test]
fn completion_offers_what_a_trait_after_deriving_has_to_know() {
    let all = ["tag: \"type\"", "names: \"camelCase\"", "unknown: Ignored"];
    let of = |code: &str| -> Vec<String> {
        let offered = offered(&format!("fn main() -> Unit {{}}\n\n{code}"));
        let labels = offered.into_iter().map(|(label, _)| label);
        labels
            .filter(|label| all.contains(&label.as_str()))
            .collect()
    };
    let start = "type A = { b: u8 }\n  deriving (Eq, ";
    assert_eq!(of(&format!("{start}Codec(")), all);
    assert_eq!(of(&format!("{start}Codec(t")), all);
    // Each once, and after the function of an opaque type as well.
    let names = "names: \"snake_case\"";
    assert_eq!(of(&format!("{start}Codec({names}, u")), [all[0], all[2]]);
    assert_eq!(of(&format!("{start}Decode(check, ")), all);
    let nothing = Vec::<String>::new();
    for other in ["", "Cod", "Codec(unknown: ", "Codec(tag: \"", "Codec(), "] {
        assert_eq!(of(&format!("{start}{other}")), nothing, "{other}");
    }
    assert_eq!(of("effect A { fn b() -> u8 } deriving (Remote("), nothing);
}

// [TYP-102], [TYP-103], [TYP-67]
#[test]
fn a_word_after_a_derived_trait_shows_what_it_means() {
    let text = "import std/encoding (Codec)\ntype A = B | C \
                deriving (Codec(tag: \"kind\", names: \"camelCase\", unknown: Ignored))\n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        memory::at(1, "textDocument/hover", "src/main.ast", 1, 32),
        memory::at(2, "textDocument/hover", "src/main.ast", 1, 46),
        memory::at(3, "textDocument/hover", "src/main.ast", 1, 66),
        memory::at(4, "textDocument/hover", "src/main.ast", 1, 77),
    ];
    let mut package = Memory::new(&[("src/main.ast", text)]);
    let (found, _) = memory::session(&mut package, &messages);
    for (id, wanted) in [
        (1, "the name of the variant"),
        (2, "UPPER_CASE"),
        (3, "Takes no notice"),
        (4, "Takes no notice"),
    ] {
        let hover = memory::answer(&found, id)["result"]["contents"]["value"].to_string();
        assert!(hover.contains(wanted), "{id}: {hover}");
    }
}
