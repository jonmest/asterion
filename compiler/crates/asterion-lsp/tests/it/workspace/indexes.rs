//! Folders whose module is an index: others see the index, and jumps lead to the real place.

use serde_json::{Value, json};

use crate::workspace::world::{Member, World, member};

const INDEX: &str = "\
/// Reading
pub import yaml/parser (parse, Document)

/// Writing
pub import yaml/writer (written_out)
";

const PARSER: &str = "\
/// What a text holds.
pub(pkg) type Document = { text: String }

/// Reads a text.
pub(pkg) fn parse(text: String) -> Document { Document { text } }
";

const WRITER: &str = "\
import yaml/parser (Document)

/// Writes a document.
pub(pkg) fn written_out(document: Document) -> String { document.text }
";

fn data(files: &[(&str, &str)]) -> Member {
    let mut all = vec![
        ("yaml/lib", INDEX),
        ("yaml/parser", PARSER),
        ("yaml/writer", WRITER),
    ];
    all.retain(|(module, _)| files.iter().all(|(other, _)| other != module));
    all.extend(files);
    member("data", &[], &all)
}

/// The package `data`, and another one with this `main`.
fn world(main: &str) -> World {
    World::new(&[member("shop", &["data"], &[("main", main)]), data(&[])])
}

fn offered(world: &World) -> Vec<Value> {
    let answer = world.ask("textDocument/completion", &world.place());
    answer["result"]["items"].as_array().unwrap().clone()
}

fn labels(world: &World) -> Vec<String> {
    let items = offered(world).into_iter();
    items
        .map(|item| item["label"].as_str().unwrap().to_owned())
        .collect()
}

/// The files after the item called `label` was chosen.
fn chosen(world: &World, label: &str) -> World {
    let items = offered(world);
    let found: Vec<_> = items.iter().filter(|item| item["label"] == label).collect();
    assert_eq!(found.len(), 1, "{found:#?}");
    world.chosen(found[0])
}

// [PKG-24], [MOD-34]
#[test]
fn an_import_from_the_outside_is_offered_with_the_index_only() {
    let paths = labels(&world("import data/^\n"));
    assert_eq!(paths, ["yaml"]);
    let names = labels(&world("import data/yaml (^)\n"));
    assert_eq!(names, ["parse", "Document", "written_out"]);
    let changed = chosen(
        &world("pub fn f(one: Docu^) -> Unit { let _ = one }\n"),
        "Document",
    );
    let main = changed.module("shop", "main");
    assert!(main.starts_with("import data/yaml (Document)\n"), "{main}");
}

// [PKG-24], [MOD-34]
#[test]
fn a_part_of_the_folder_imports_another_part() {
    // The index imports `flow`, so `flow` cannot import the index.
    let index = format!("{INDEX}pub import yaml/flow (flow)\n");
    let flow = "pub(pkg) fn flow(one: Docu^) -> Unit { let _ = one }\n";
    let world = World::new(&[data(&[("yaml/lib", &index), ("yaml/flow", flow)])]);
    let changed = chosen(&world, "Document");
    let flow = changed.module("data", "yaml/flow");
    assert!(
        flow.starts_with("import yaml/parser (Document)\n"),
        "{flow}"
    );
    // Another module of the package gets the index.
    let world = World::new(&[data(&[(
        "other",
        "pub fn f(one: Docu^) -> Unit { let _ = one }\n",
    )])]);
    let other = chosen(&world, "Document");
    let other = other.module("data", "other");
    assert!(other.starts_with("import yaml (Document)\n"), "{other}");
}

// [PKG-24], [EXP-39], [EXP-40]
#[test]
fn a_value_and_its_type_offer_the_functions_of_every_file() {
    let start = "import data/yaml (Document)\n\npub fn f(one: Document) -> Unit { let _ = ";
    let of_value = labels(&world(&format!("{start}one.^text }}\n")));
    assert!(of_value.contains(&"written_out".to_owned()), "{of_value:?}");
    let of_type = labels(&world(&format!("{start}Document.^parse(\"\") }}\n")));
    assert!(of_type.contains(&"parse".to_owned()), "{of_type:?}");
    let of_module = labels(&world(&format!("{start}yaml.^parse(\"\") }}\n")));
    assert_eq!(of_module, ["parse", "Document", "written_out"]);
}

// [PKG-24], [MOD-45]
#[test]
fn a_function_that_the_index_does_not_pass_on_is_offered_to_nobody() {
    let more =
        "import yaml/parser (Document)\n\npub(pkg) fn size_of(document: Document) -> usize { 1 }\n";
    let user = "import yaml (Document)\nimport yaml/more\n\n\
                pub fn f(one: Document) -> usize { let _ = one.^text\n  more.size_of(one) }\n";
    let world = World::new(&[data(&[("yaml/more", more), ("other", user)])]);
    let of_value = labels(&world);
    assert!(of_value.contains(&"written_out".to_owned()), "{of_value:?}");
    assert!(!of_value.contains(&"size_of".to_owned()), "{of_value:?}");
}

// [PKG-24], [MOD-34]
#[test]
fn a_jump_leads_to_the_declaration_and_not_to_the_index() {
    let uses = [
        "import data/yaml (^written_out, parse)\n\npub fn f() -> String { written_out(parse(\"\")) }\n",
        "import data/yaml\n\npub fn f() -> String { yaml.^written_out(yaml.parse(\"\")) }\n",
        "import data/yaml\n\npub fn f() -> String { yaml.parse(\"\").^written_out() }\n",
    ];
    for text in uses {
        let world = world(text);
        let place = world.ask("textDocument/definition", &world.place());
        assert_eq!(
            place["result"]["uri"], "file:///work/data/src/yaml/writer.ast",
            "{text}"
        );
        let shown = world.ask("textDocument/hover", &world.place()).to_string();
        assert!(shown.contains("Writes a document."), "{shown}");
    }
}

// [PKG-24], [MOD-33]
#[test]
fn renaming_a_declaration_changes_the_index() {
    let writer = WRITER.replace("fn written_out", "fn ^written_out");
    let user = "import data/yaml (parse)\n\npub fn f() -> String { parse(\"\").written_out() }\n";
    let world = World::new(&[
        data(&[("yaml/writer", &writer)]),
        member("shop", &["data"], &[("main", user)]),
    ]);
    let changed = world.renamed("text_of").unwrap();
    changed.is_right();
    let index = changed.module("data", "yaml/lib");
    assert!(
        index.ends_with("pub import yaml/writer (text_of)\n"),
        "{index}"
    );
    let main = changed.module("shop", "main");
    assert!(main.contains("parse(\"\").text_of()"), "{main}");
}

// [PKG-24], [MOD-01]
#[test]
fn renaming_the_module_of_a_folder_renames_the_folder() {
    let world =
        world("import data/^yaml\n\npub fn f() -> String { yaml.parse(\"\").written_out() }\n");
    let changed = world.renamed("notes").unwrap();
    changed.is_right();
    let index = changed.module("data", "notes/lib");
    assert!(
        index.contains("pub import notes/parser (parse, Document)\n"),
        "{index}"
    );
    let writer = changed.module("data", "notes/writer");
    assert!(
        writer.starts_with("import notes/parser (Document)\n"),
        "{writer}"
    );
    let main = changed.module("shop", "main");
    assert!(main.starts_with("import data/notes\n"), "{main}");
}

// [PKG-24], [MOD-01]
#[test]
fn moving_a_part_changes_the_index_and_nobody_else() {
    let world =
        world("import data/yaml\n\npub fn f() -> String { yaml.parse(\"\").written_out() }\n");
    let uri = |path: &str| format!("file:///work/data/src/{path}.ast");
    let move_to = |from: &str, to: &str| {
        let files = json!({ "files": [{ "oldUri": uri(from), "newUri": uri(to) }] });
        let answer = world.ask("workspace/willRenameFiles", &files);
        let edits = answer["result"]["changes"]
            .as_object()
            .into_iter()
            .flatten();
        let mut all: Vec<_> = edits
            .map(|(uri, edits)| json!({ "textDocument": { "uri": uri }, "edits": edits }))
            .collect();
        all.push(json!({ "kind": "rename", "oldUri": uri(from), "newUri": uri(to) }));
        world.with(&json!({ "documentChanges": all }))
    };
    let changed = move_to("yaml/parser", "yaml/reading/documents");
    changed.is_right();
    let index = changed.module("data", "yaml/lib");
    assert!(index.contains("yaml/reading/documents (parse"), "{index}");
    assert_eq!(changed.module("shop", "main"), world.module("shop", "main"));
    // The index can go to a file next to the folder, and back: the module stays the same.
    move_to("yaml/lib", "yaml").is_right();
}

// [PKG-24], [ARC-24]
#[test]
fn a_new_import_of_an_index_comes_before_what_it_passes_on() {
    let index = format!("{INDEX}\npub fn wait(clock: Clo^) -> Unit {{ let _ = clock }}\n");
    let world = World::new(&[data(&[("yaml/lib", &index)])]);
    let changed = chosen(&world, "Clock");
    let index = changed.module("data", "yaml/lib");
    assert!(
        index.starts_with("import std/time (Clock)\n\n/// Reading\npub import yaml/parser ("),
        "{index}"
    );
    // The names that an index can pass on are offered as for every import.
    let world = World::new(&[data(&[("other", "pub import yaml/writer (^)\n")])]);
    assert_eq!(labels(&world), ["written_out"]);
}
