//! A module has the name of its file: renaming one renames the other, and the imports.

use serde_json::json;

use crate::workspace::world::{World, member};

const STORE: &str =
    "pub type Store = { count: i32 }\n\npub fn empty() -> Store { Store { count: 0 } }\n";

const MAIN: &str = "\
import ^store (Store)
import std/core/list

pub fn count(start: i32) -> i32 {
  let kept: Store = store.empty()
  let again: store.Store = kept
  again.count + list.len([1]).try_to_i32().unwrap_or(start)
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
    assert!(main.starts_with("import storage (Store)\n"), "{main}");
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
        "`start` would then mean something else in shop/src/main.ast:5: choose another name"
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
            .starts_with("import data/kept_store (Store)\n")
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
}

// [PKG-24]
#[test]
fn a_folder_that_the_editor_moves_takes_its_modules_along() {
    let world = World::new(&[member(
        "shop",
        &[],
        &[
            (
                "main",
                "import data/store\nimport data/deep/one\n\npub fn f() -> i32 { store.count() + one.count() }\n",
            ),
            ("data/store", "pub fn count() -> i32 { 1 }\n"),
            ("data/deep/one", "pub fn count() -> i32 { 1 }\n"),
        ],
    )]);
    let files = json!({ "files": [{
        "oldUri": "file:///work/shop/src/data",
        "newUri": "file:///work/shop/src/kept",
    }] });
    let answer = world.ask("workspace/willRenameFiles", &files);
    let changed = world.with(&answer["result"]);
    let main = changed.module("shop", "main");
    assert!(
        main.starts_with("import kept/store\nimport kept/deep/one\n\n"),
        "{main}"
    );
}
