//! A module has the name of its file: renaming one renames the other, and the imports.

use serde_json::json;

use crate::workspace::world::{World, member};

const STORE: &str =
    "pub type Store = { count: i32 }\n\npub fn empty() -> Store { Store { count: 0 } }\n";

const MAIN: &str = "\
import ^store with Store
import std/list

pub fn count(start: i32) -> i32 {
  let kept: Store = store.empty()
  let again: store.Store = kept
  again.count + list.len([1].to_list()).try_to_i32().unwrap_or(start)
}
";

fn world() -> World {
    let user = "import shop/store as kept\n\npub fn none() -> kept.Store { kept.empty() }\n";
    let deep = "import store\n\npub fn one() -> store.Store { store.empty() }\n";
    World::new(&[
        member(
            "shop",
            &[],
            &[("main", MAIN), ("store", STORE), ("deep/one", deep)],
        ),
        member("shop_page", &["shop"], &[("lib", user)]),
    ])
}

// [PKG-24]
#[test]
fn a_module_is_renamed_with_its_file_and_its_imports() {
    let changed = world().renamed("storage").unwrap();
    changed.is_right();
    assert_eq!(changed.module("shop", "storage"), STORE);
    let main = changed.module("shop", "main");
    assert!(main.starts_with("import storage with Store\n"), "{main}");
    assert!(main.contains("let kept: Store = storage.empty()"), "{main}");
    assert!(main.contains("let again: storage.Store = kept"), "{main}");
    // The name after `as` stays.
    assert_eq!(
        changed.module("shop_page", "lib"),
        "import shop/storage as kept\n\npub fn none() -> kept.Store { kept.empty() }\n"
    );
}

// [PKG-24]
#[test]
fn a_module_does_not_get_a_name_that_changes_other_code() {
    let kept = world().renamed("start").err().unwrap().0;
    assert_eq!(
        kept,
        "`start` would then stand for something else in shop/src/main.ast:5"
    );
    let main = world().renamed("main").err().unwrap().0;
    assert_eq!(main, "`main` already exists here");
}

// [PKG-24]
#[test]
fn a_package_keeps_its_name() {
    let user = "import ^shop\n\npub fn one() -> i32 { shop.one() }\n";
    let world = World::new(&[
        member("shop", &[], &[("lib", "pub fn one() -> i32 { 1 }\n")]),
        member("shop_page", &["shop"], &[("lib", user)]),
    ]);
    let refused = world.renamed("market").err().unwrap().0;
    assert!(refused.contains("`shop` is a package"), "{refused}");
}

// [PKG-24]
#[test]
fn a_file_that_the_editor_moves_changes_the_imports() {
    let world = world();
    let files = json!({ "files": [{
        "oldUri": "file:///work/shop/src/store.ast",
        "newUri": "file:///work/shop/src/data/kept_store.ast",
    }] });
    let answer = world.ask("workspace/willRenameFiles", &files);
    let edit = &answer["result"];
    // The editor moves the file itself.
    let uri = |path| format!("file:///work/shop/src/{path}.ast");
    let edits = edit["changes"].as_object().unwrap().iter();
    let mut all: Vec<_> = edits
        .map(|(uri, edits)| json!({ "textDocument": { "uri": uri }, "edits": edits }))
        .collect();
    all.push(json!({ "kind": "rename", "oldUri": uri("store"), "newUri": uri("data/kept_store") }));
    let changed = world.with(&json!({ "documentChanges": all }));
    changed.is_right();
    assert!(
        changed
            .module("shop", "main")
            .starts_with("import data/kept_store with Store\n")
    );
    assert!(
        changed
            .module("shop_page", "lib")
            .starts_with("import shop/data/kept_store as kept\n")
    );
    assert!(
        changed
            .module("shop", "deep/one")
            .contains("{ kept_store.empty() }")
    );

    // A folder takes its modules along.
    let files = json!({ "files": [{
        "oldUri": "file:///work/shop/src/deep",
        "newUri": "file:///work/shop/src/far",
    }] });
    assert_eq!(
        world.ask("workspace/willRenameFiles", &files)["result"],
        json!(null)
    );
}
