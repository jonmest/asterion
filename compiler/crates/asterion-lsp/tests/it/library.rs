//! Files of the standard library that are open themselves: those that somebody works on, and copies
//! that are only there to be read.

use std::path::{Path, PathBuf};

use asterion_lsp::{Host, Loaded, Role, Unreadable};
use serde_json::{Value, json};

use crate::memory::{self, LIBRARY_FOLDER};

/// Where somebody works on the library.
const WORK: &str = "/work/asterion/stdlib/src";

/// The copy of another version.
const OTHER: &str = "/cache/asterion/0.0.0-other/stdlib";

/// Three folders with the library.
#[derive(Default)]
struct Shelf {
    /// The modules that have another text on the disk where somebody works, or none.
    work: Vec<(&'static str, Option<String>)>,
    /// The same for the other version.
    other: Vec<(&'static str, Option<String>)>,
}

impl Host for Shelf {
    fn packages(&mut self, path: &Path) -> Result<Loaded, Unreadable> {
        let copy = Role::LibraryCopy;
        if path.starts_with(WORK) {
            Ok(memory::library(WORK, Role::Library, &self.work))
        } else if path.starts_with(OTHER) {
            Ok(memory::library(OTHER, copy, &self.other))
        } else if path.starts_with(LIBRARY_FOLDER) {
            Ok(memory::library(LIBRARY_FOLDER, copy, &[]))
        } else {
            Err(Unreadable::Packages("no package".to_owned()))
        }
    }

    fn real_path(&mut self, path: &Path) -> PathBuf {
        path.to_owned()
    }

    fn library_folder(&mut self) -> Option<PathBuf> {
        Some(PathBuf::from(LIBRARY_FOLDER))
    }
}

/// The text of a module as the compiler brings it.
fn text(module: &str) -> &'static str {
    let mut all = asterion_compile::library();
    all.find(|(name, _)| *name == module).unwrap().1
}

/// The text with one place replaced.
fn with(module: &str, old: &str, new: &str) -> String {
    let text = text(module);
    assert!(text.contains(old), "{module} has no {old}");
    text.replacen(old, new, 1)
}

fn uri(folder: &str, file: &str) -> String {
    format!("file://{folder}/{file}")
}

fn open(folder: &str, file: &str, text: &str) -> Value {
    let document =
        json!({ "uri": uri(folder, file), "languageId": "asterion", "version": 1, "text": text });
    memory::notification("textDocument/didOpen", &json!({ "textDocument": document }))
}

fn change(folder: &str, file: &str, text: &str) -> Value {
    let params = json!({
        "textDocument": { "uri": uri(folder, file), "version": 2 },
        "contentChanges": [{ "text": text }],
    });
    memory::notification("textDocument/didChange", &params)
}

/// A question about the place right after `before` in a file with this text.
struct Place<'text> {
    folder: &'text str,
    file: &'text str,
    text: &'text str,
    before: &'text str,
}

impl Place<'_> {
    fn ask(&self, id: i64, method: &str) -> Value {
        let at = self.text.find(self.before).unwrap() + self.before.len();
        let before = self.text.get(..at).unwrap();
        let line_start = before.rfind('\n').map_or(0, |end| end + 1);
        let position =
            json!({ "line": before.matches('\n').count(), "character": at - line_start });
        let params = json!({
            "textDocument": { "uri": uri(self.folder, self.file) },
            "position": position,
            "range": { "start": position, "end": position },
            "context": { "includeDeclaration": true, "diagnostics": [] },
        });
        memory::request(id, method, &params)
    }
}

fn session(shelf: &mut Shelf, messages: &[Value]) -> Vec<Value> {
    let first = [memory::initialize(&["utf-8"])];
    memory::session(shelf, &[&first, messages].concat()).0
}

/// The errors and warnings that the editor shows at the end, each with the end of its address.
fn shown(messages: &[Value]) -> Vec<String> {
    let mut files: Vec<(String, Vec<Value>)> = Vec::new();
    for (uri, diagnostics) in memory::published(messages) {
        files.retain(|(known, _)| *known != uri);
        files.push((uri, diagnostics));
    }
    let mut all: Vec<_> = files
        .iter()
        .flat_map(|(uri, diagnostics)| {
            diagnostics.iter().map(move |diagnostic| {
                let line = diagnostic["range"]["start"]["line"].as_u64().unwrap() + 1;
                let message = diagnostic["message"].as_str().unwrap();
                let message = message.lines().next().unwrap();
                format!("{}:{line}: {message}", uri.rsplit('/').next().unwrap())
            })
        })
        .collect();
    all.sort();
    all
}

/// Those that are not there without a change.
fn new_ones(messages: &[Value]) -> Vec<String> {
    let mut all = shown(messages);
    let before = session(
        &mut Shelf::default(),
        &[open(WORK, "paths.ast", text("std/system/paths/paths"))],
    );
    let before = shown(&before);
    all.retain(|one| !before.contains(one));
    all
}

/// Asks everything about `std/system/files` in one of the folders.
fn walk_through(folder: &str) {
    let source = text("std/system/files/whole");
    let at = |before| Place {
        folder,
        file: "files.ast",
        text: source,
        before,
    };
    let document = json!({ "textDocument": { "uri": uri(folder, "files.ast") } });
    let messages = [
        open(folder, "files.ast", source),
        at("pub effect File").ask(1, "textDocument/hover"),
        at("-> Option").ask(2, "textDocument/definition"),
        at("pub effect File").ask(3, "textDocument/references"),
        memory::request(4, "textDocument/documentSymbol", &document),
        memory::request(5, "textDocument/semanticTokens/full", &document),
        at("pub effect File").ask(6, "textDocument/documentHighlight"),
        at("pub effect File").ask(7, "textDocument/prepareRename"),
    ];
    let answers = session(&mut Shelf::default(), &messages);
    let result = |id| memory::answer(&answers, id)["result"].clone();
    assert!(result(1).to_string().contains("pub effect Files {"));
    assert_eq!(result(2)["uri"], uri(folder, "prelude.ast"));
    let used = result(3).to_string();
    for file in ["files.ast", "compress/zip.ast"] {
        assert!(used.contains(&uri(folder, file)), "{file}: {used}");
    }
    assert!(result(4).as_array().unwrap().len() > 10);
    assert!(result(5)["data"].as_array().unwrap().len() > 1000);
    assert!(result(6).as_array().unwrap().len() > 1);
    let refused = memory::answer(&answers, 7)["error"]["message"].clone();
    assert_eq!(refused, "names in the standard library cannot be renamed");
    let errors = shown(&answers);
    assert!(
        errors.iter().all(|error| !error.starts_with("files.ast")),
        "{errors:?}"
    );
}

// [PKG-24]
#[test]
fn a_person_walks_through_the_library_that_somebody_works_on() {
    walk_through(WORK);
}

// [PKG-24]
#[test]
fn a_person_walks_through_a_copy_of_the_library() {
    walk_through(LIBRARY_FOLDER);
}

// [PKG-24]
#[test]
fn a_mistake_in_the_library_is_shown_and_goes_away() {
    let wrong = format!(
        "{}\npub fn added() -> i32 {{ true }}\n",
        text("std/system/paths/paths")
    );
    let line = wrong.lines().count();
    let mut messages = vec![
        open(WORK, "paths.ast", text("std/system/paths/paths")),
        change(WORK, "paths.ast", &wrong),
    ];
    let found = new_ones(&session(&mut Shelf::default(), &messages));
    let expected = format!("paths.ast:{line}: this should be `i32`, but is `Bool`");
    assert_eq!(found, [expected]);
    messages.push(change(WORK, "paths.ast", text("std/system/paths/paths")));
    let found = new_ones(&session(&mut Shelf::default(), &messages));
    assert_eq!(found, [""; 0]);
}

// [PKG-24]
#[test]
fn a_file_uses_what_another_changed_file_of_the_library_has() {
    let added = format!(
        "{}\npub fn added() -> i32 {{ 1 }}\n",
        text("std/system/paths/paths")
    );
    let user = format!(
        "{}\nfn uses_added() -> String {{ paths.added() }}\n",
        with(
            "std/csv/table",
            "import std/system/files",
            "import std/system/files\nimport std/system/paths\n"
        )
    );
    let messages = [
        open(WORK, "paths.ast", &added),
        open(WORK, "csv/table.ast", &user),
    ];
    let found = new_ones(&session(&mut Shelf::default(), &messages));
    assert!(
        found
            .iter()
            .any(|one| one.contains("should be `String`, but is `i32`")),
        "{found:?}"
    );
    assert!(
        !found.iter().any(|one| one.contains("does not declare")),
        "{found:?}"
    );
}

// [PKG-24]
#[test]
fn a_changed_declaration_shows_errors_in_other_files_of_the_library() {
    let renamed = with("std/system/paths/paths", "pub fn join(", "pub fn joined(");
    let messages = [
        open(WORK, "paths.ast", text("std/system/paths/paths")),
        change(WORK, "paths.ast", &renamed),
    ];
    let found = new_ones(&session(&mut Shelf::default(), &messages));
    assert!(
        found
            .iter()
            .any(|one| one.starts_with("files.ast")
                && one.ends_with("`paths` does not declare `join`")),
        "{found:?}"
    );
}

// [PKG-24]
#[test]
fn a_place_is_right_after_lines_were_added_above_it() {
    let moved = format!("// One line more.\n{}", text("std/system/paths/paths"));
    let source = text("std/system/files/whole");
    let place = Place {
        folder: WORK,
        file: "files.ast",
        text: source,
        before: "    paths.joi",
    };
    let messages = [
        open(WORK, "paths.ast", text("std/system/paths/paths")),
        open(WORK, "files.ast", source),
        place.ask(1, "textDocument/definition"),
        change(WORK, "paths.ast", &moved),
        place.ask(2, "textDocument/definition"),
    ];
    let answers = session(&mut Shelf::default(), &messages);
    let line = |id| {
        let result = &memory::answer(&answers, id)["result"];
        assert_eq!(result["uri"], uri(WORK, "paths.ast"));
        result["range"]["start"]["line"].as_u64().unwrap()
    };
    assert_eq!(line(2), line(1) + 1);
}

// [PKG-24]
#[test]
fn completion_works_in_a_changed_file_of_the_library() {
    let typed = format!(
        "{}\nfn first_of(texts: Array[String]) -> i32 {{\n  texts.\n}}\n",
        text("std/system/paths/paths")
    );
    let place = Place {
        folder: WORK,
        file: "paths.ast",
        text: &typed,
        before: "\n  texts.",
    };
    let messages = [
        open(WORK, "paths.ast", text("std/system/paths/paths")),
        change(WORK, "paths.ast", &typed),
        place.ask(1, "textDocument/completion"),
    ];
    let answers = session(&mut Shelf::default(), &messages);
    let found = memory::answer(&answers, 1)["result"].to_string();
    assert!(found.contains(r#""label":"map""#), "{found}");
}

// [PKG-24]
#[test]
fn a_copy_of_the_library_shows_no_problems_and_offers_no_changes() {
    let wrong = format!(
        "{}\npub fn added(items: Array[i32], at: i32) -> i32 {{ items[at] + true }}\n",
        text("std/system/paths/paths")
    );
    let place = Place {
        folder: LIBRARY_FOLDER,
        file: "paths.ast",
        text: &wrong,
        before: "items[at] + tr",
    };
    let messages = [
        open(LIBRARY_FOLDER, "paths.ast", &wrong),
        place.ask(1, "textDocument/codeAction"),
    ];
    let answers = session(&mut Shelf::default(), &messages);
    assert_eq!(shown(&answers), [""; 0]);
    assert_eq!(memory::answer(&answers, 1)["result"], json!([]));
}

// [PKG-24]
#[test]
fn the_folder_of_another_version_is_read_as_what_it_is() {
    // That version had one module less, a function that is gone now, and more lines before `join`.
    let older = with(
        "std/system/paths/paths",
        "pub fn join(",
        "pub fn before() -> i32 { 1 }\n\npub fn join(",
    );
    let user = format!(
        "{}\nfn old() -> i32 {{ paths.before() }}\n",
        text("std/system/files/whole")
    );
    let mut shelf = Shelf {
        other: vec![
            ("std/system/paths/paths", Some(older.clone())),
            ("std/system/files/whole", Some(user.clone())),
            ("std/yaml", None),
        ],
        ..Shelf::default()
    };
    let at = |before| Place {
        folder: OTHER,
        file: "files.ast",
        text: &user,
        before,
    };
    let messages = [
        open(OTHER, "files.ast", &user),
        at("{ paths.befo").ask(1, "textDocument/definition"),
        at("{ paths.befo").ask(2, "textDocument/hover"),
    ];
    let answers = session(&mut shelf, &messages);
    assert_eq!(shown(&answers), [""; 0]);
    let place = &memory::answer(&answers, 1)["result"];
    assert_eq!(place["uri"], uri(OTHER, "paths.ast"));
    let line = older.lines().position(|line| line.contains("fn before()"));
    assert_eq!(place["range"]["start"]["line"], json!(line));
    let hover = memory::answer(&answers, 2)["result"].to_string();
    assert!(hover.contains("pub fn before() -> i32"), "{hover}");
}
