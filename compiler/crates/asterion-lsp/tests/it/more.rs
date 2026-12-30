//! Completion in imports and record literals, and questions across packages.

use std::path::{Path, PathBuf};

use asterion_compile::{Dependency, Library, Origin, Package, Source, Used};
use asterion_lsp::{Ending, Host, Loaded, Role, Unreadable};
use serde_json::{Value, json};

use crate::memory;

const MAIN_ROOT: &str = "/work/shop";
const LIB_ROOT: &str = "/work/lib";
const GIT_ROOT: &str = "/work/cache/git/abc";

struct World {
    packages: Vec<Package>,
    roots: Vec<PathBuf>,
    git_roots: Vec<PathBuf>,
}

fn source(root: &str, path: &str, module: &str, text: &str) -> Source {
    Source {
        path: format!("{root}/src/{path}"),
        module: module.to_owned(),
        text: text.to_owned(),
        origin: Origin::Source,
    }
}

fn simple_package(name: &str, sources: Vec<Source>) -> Package {
    Package {
        name: Some(name.to_owned()),
        line: Some("1.x".to_owned()),
        sources,
        ..Package::default()
    }
}

impl Host for World {
    fn packages(&mut self, path: &Path) -> Result<Loaded, Unreadable> {
        let text = path.to_string_lossy();
        for (index, root) in self.roots.iter().enumerate() {
            if Path::new(text.as_ref()).starts_with(root) {
                return Ok(Loaded {
                    root: root.clone(),
                    packages: self.packages[index..].to_vec(),
                    role: Role::Program,
                });
            }
        }
        Err(Unreadable::Packages(format!(
            "{}: no package",
            path.display()
        )))
    }

    fn real_path(&mut self, path: &Path) -> PathBuf {
        path.to_owned()
    }

    fn library_folder(&mut self) -> Option<PathBuf> {
        Some(PathBuf::from(memory::LIBRARY_FOLDER))
    }

    fn is_git_file(&self, path: &Path) -> bool {
        self.git_roots.iter().any(|root| path.starts_with(root))
    }

    fn workspace_files(&mut self, path: &Path) -> Vec<PathBuf> {
        self.roots
            .iter()
            .filter(|root| !path.starts_with(root))
            .map(|root| root.join("asterion.toml"))
            .collect()
    }
}

thread_local! {
    static LIBRARY: Library = Library::new();
}

fn run(host: &mut impl Host, messages: &[Value]) -> Vec<Value> {
    let mut input = Vec::new();
    for message in messages {
        let body = message.to_string();
        input.extend(format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes());
    }
    let mut output = Vec::new();
    let ending =
        LIBRARY.with(|library| asterion_lsp::serve(input.as_slice(), &mut output, host, library));
    assert_eq!(ending.unwrap(), Ending::Abrupt);
    let mut messages = Vec::new();
    let mut rest = output.as_slice();
    while !rest.is_empty() {
        let text = String::from_utf8_lossy(rest);
        let (header, _) = text.split_once("\r\n\r\n").unwrap();
        let length: usize = header
            .strip_prefix("Content-Length: ")
            .unwrap()
            .parse()
            .unwrap();
        let start = header.len() + 4;
        messages.push(serde_json::from_slice(&rest[start..start + length]).unwrap());
        rest = &rest[start + length..];
    }
    messages
}

fn uri(root: &str, path: &str) -> String {
    format!("file://{root}/src/{path}")
}

fn initialize() -> Value {
    json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "capabilities": {} } })
}

fn open(root: &str, path: &str, text: &str) -> Value {
    memory::notification(
        "textDocument/didOpen",
        &json!({ "textDocument": { "uri": uri(root, path), "languageId": "asterion", "version": 1, "text": text } }),
    )
}

fn at(id: i64, method: &str, place: (&str, &str), line: u32, character: u32) -> Value {
    let (root, path) = place;
    memory::request(
        id,
        method,
        &json!({
            "textDocument": { "uri": uri(root, path) },
            "position": { "line": line, "character": character },
        }),
    )
}

fn answer(messages: &[Value], id: i64) -> &Value {
    memory::answer(messages, id)
}

fn labels(answer: &Value) -> Vec<String> {
    answer["result"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["label"].as_str().unwrap().to_owned())
        .collect()
}

fn simple_world(main: &str, lib: &str) -> World {
    let main_package = Package {
        name: Some("shop".to_owned()),
        dependencies: vec![Dependency {
            name: "lib".to_owned(),
            package: 1,
            used: Used::Everywhere,
        }],
        sources: vec![source(MAIN_ROOT, "main.ast", "main", main)],
        ..Package::default()
    };
    let lib_package = simple_package("lib", vec![source(LIB_ROOT, "lib.ast", "lib", lib)]);
    World {
        packages: vec![main_package, lib_package],
        roots: vec![PathBuf::from(MAIN_ROOT), PathBuf::from(LIB_ROOT)],
        git_roots: Vec::new(),
    }
}

// [PKG-24]
#[test]
fn completion_in_imports_offers_modules_and_visible_names() {
    let geometry = "pub type Point = { x: f64 }\npub fn origin() -> Point { Point { x: 0.0 } }\n";
    let main = "import std/\nfn main() -> Unit { }\n";
    let host = |text: &str| World {
        packages: vec![Package {
            sources: vec![
                source(MAIN_ROOT, "main.ast", "main", text),
                source(MAIN_ROOT, "geometry.ast", "geometry", geometry),
            ],
            ..Package::default()
        }],
        roots: vec![PathBuf::from(MAIN_ROOT)],
        git_roots: Vec::new(),
    };
    let mut first = host(main);
    let messages = run(
        &mut first,
        &[
            initialize(),
            open(MAIN_ROOT, "main.ast", main),
            at(1, "textDocument/completion", (MAIN_ROOT, "main.ast"), 0, 12),
        ],
    );
    let std_labels = labels(answer(&messages, 1));
    assert!(
        std_labels.contains(&"core/list".to_owned()),
        "{std_labels:?}"
    );
    assert!(
        std_labels.contains(&"system/console".to_owned()),
        "{std_labels:?}"
    );
    // The names can also be on lines of their own, and the bracket may be open still.
    for (import, line, column) in [
        ("import geometry ()", 0, 17),
        ("import geometry (", 0, 17),
        ("import geometry (\n  Point,\n  \n)", 2, 2),
    ] {
        let main = format!("{import}\nfn main() -> Unit {{ }}\n");
        let mut second = host(&main);
        let messages = run(
            &mut second,
            &[
                initialize(),
                open(MAIN_ROOT, "main.ast", &main),
                at(
                    1,
                    "textDocument/completion",
                    (MAIN_ROOT, "main.ast"),
                    line,
                    column,
                ),
            ],
        );
        let names = labels(answer(&messages, 1));
        assert_eq!(names, ["Point", "origin"], "{import}: {names:?}");
    }
}

// [PKG-24]
#[test]
fn completion_in_a_record_literal_offers_its_fields() {
    let geometry = "pub type Point = { x: f64, y: f64 }\n";
    let main = "import geometry (Point)\nfn main() -> Unit {\n  let p = Point { \n}\n";
    let mut host = World {
        packages: vec![Package {
            sources: vec![
                source(MAIN_ROOT, "main.ast", "main", main),
                source(MAIN_ROOT, "geometry.ast", "geometry", geometry),
            ],
            ..Package::default()
        }],
        roots: vec![PathBuf::from(MAIN_ROOT)],
        git_roots: Vec::new(),
    };
    let messages = run(
        &mut host,
        &[
            initialize(),
            open(MAIN_ROOT, "main.ast", main),
            at(1, "textDocument/completion", (MAIN_ROOT, "main.ast"), 2, 16),
        ],
    );
    let found = labels(answer(&messages, 1));
    assert_eq!(found, ["x", "y"], "{found:?} {messages:#?}");
}

// [PKG-24], [EXP-53]
#[test]
fn completion_offers_the_variables_of_a_let_only_after_it() {
    let main = "fn main() -> Unit {\n  let number: Option[i32] = None\n  \
                let Some(numeral) = number else { return num }\n  let _ = num\n}\n";
    let mut host = World {
        packages: vec![Package {
            sources: vec![source(MAIN_ROOT, "main.ast", "main", main)],
            ..Package::default()
        }],
        roots: vec![PathBuf::from(MAIN_ROOT)],
        git_roots: Vec::new(),
    };
    let messages = run(
        &mut host,
        &[
            initialize(),
            open(MAIN_ROOT, "main.ast", main),
            at(1, "textDocument/completion", (MAIN_ROOT, "main.ast"), 2, 46),
            at(2, "textDocument/completion", (MAIN_ROOT, "main.ast"), 3, 13),
        ],
    );
    let variables = |id| {
        let mut names = labels(answer(&messages, id));
        names.retain(|name| name.starts_with("num"));
        names
    };
    assert_eq!(variables(1), ["number"]);
    assert_eq!(variables(2), ["numeral", "number"]);
}

// [PKG-24]
#[test]
fn completion_after_an_effect_name_offers_its_operations() {
    let main =
        "effect Log { fn write(text: String) -> Unit }\nfn main() -> Unit does Log {\n  Log.\n}\n";
    let mut host = World {
        packages: vec![Package {
            sources: vec![source(MAIN_ROOT, "main.ast", "main", main)],
            ..Package::default()
        }],
        roots: vec![PathBuf::from(MAIN_ROOT)],
        git_roots: Vec::new(),
    };
    let messages = run(
        &mut host,
        &[
            initialize(),
            open(MAIN_ROOT, "main.ast", main),
            at(1, "textDocument/completion", (MAIN_ROOT, "main.ast"), 2, 6),
        ],
    );
    let names = labels(answer(&messages, 1));
    assert!(names.contains(&"write".to_owned()), "{names:?}");
}

const LIB: &str = "/// Adds one.\npub fn add_one(value: i32) -> i32 { value + 1 }\n";

const DEP_MAIN: &str =
    "import lib (add_one)\n\nfn main() -> Unit {\n  let answer = add_one(1)\n  let _ = answer\n}\n";

// [PKG-24]
#[test]
fn definition_hover_and_references_work_in_a_path_dependency() {
    let mut world = simple_world(DEP_MAIN, LIB);
    let messages = run(
        &mut world,
        &[
            initialize(),
            open(MAIN_ROOT, "main.ast", DEP_MAIN),
            at(1, "textDocument/definition", (MAIN_ROOT, "main.ast"), 3, 15),
            at(2, "textDocument/hover", (MAIN_ROOT, "main.ast"), 3, 15),
            {
                let mut request = at(3, "textDocument/references", (MAIN_ROOT, "main.ast"), 3, 15);
                request["params"]["context"] = json!({ "includeDeclaration": true });
                request
            },
        ],
    );
    let definition = &answer(&messages, 1)["result"];
    assert_eq!(definition["uri"], uri(LIB_ROOT, "lib.ast"));
    assert_eq!(
        definition["range"]["start"],
        json!({ "line": 1, "character": 7 })
    );
    let hover = answer(&messages, 2)["result"]["contents"]["value"]
        .as_str()
        .unwrap();
    assert!(
        hover.contains("pub fn add_one(value: i32) -> i32"),
        "{hover}"
    );
    assert!(hover.contains("Adds one."), "{hover}");
    let references = answer(&messages, 3)["result"].as_array().unwrap();
    assert_eq!(references.len(), 3, "{references:#?}");
}

fn git_world() -> World {
    let main = "import gitlib (add_one)\n\nfn main() -> Unit {\n  let answer = add_one(1)\n  let _ = answer\n}\n";
    let git_source = source(GIT_ROOT, "lib.ast", "lib", LIB);
    let main_package = Package {
        name: Some("shop".to_owned()),
        dependencies: vec![Dependency {
            name: "gitlib".to_owned(),
            package: 1,
            used: Used::Everywhere,
        }],
        sources: vec![source(MAIN_ROOT, "main.ast", "main", main)],
        ..Package::default()
    };
    let git_package = simple_package("gitlib", vec![git_source]);
    World {
        packages: vec![main_package, git_package],
        roots: vec![PathBuf::from(MAIN_ROOT), PathBuf::from(GIT_ROOT)],
        git_roots: vec![PathBuf::from(GIT_ROOT)],
    }
}

// [PKG-24]
#[test]
fn definition_hover_and_references_work_in_a_git_package_and_rename_refuses_it() {
    let main = "import gitlib (add_one)\n\nfn main() -> Unit {\n  let answer = add_one(1)\n  let _ = answer\n}\n";
    let mut world = git_world();
    let mut rename = at(4, "textDocument/rename", (MAIN_ROOT, "main.ast"), 3, 15);
    rename["params"]["newName"] = json!("plus_one");
    let messages = run(
        &mut world,
        &[
            initialize(),
            open(MAIN_ROOT, "main.ast", main),
            at(1, "textDocument/definition", (MAIN_ROOT, "main.ast"), 3, 15),
            at(2, "textDocument/hover", (MAIN_ROOT, "main.ast"), 3, 15),
            {
                let mut request = at(3, "textDocument/references", (MAIN_ROOT, "main.ast"), 3, 15);
                request["params"]["context"] = json!({ "includeDeclaration": true });
                request
            },
            rename,
        ],
    );
    assert_eq!(
        answer(&messages, 1)["result"]["uri"],
        uri(GIT_ROOT, "lib.ast")
    );
    let hover = answer(&messages, 2)["result"]["contents"]["value"]
        .as_str()
        .unwrap();
    assert!(
        hover.contains("pub fn add_one(value: i32) -> i32"),
        "{hover}"
    );
    assert_eq!(answer(&messages, 3)["result"].as_array().unwrap().len(), 3);
    let error = answer(&messages, 4)["error"]["message"].as_str().unwrap();
    assert!(error.contains("Git"), "{error}");
}

// [PKG-24]
#[test]
fn definition_hover_and_references_work_into_the_standard_library() {
    let main = "fn size(items: Array[i32]) -> usize { items.len() }\n";
    let mut world = World {
        packages: vec![Package {
            sources: vec![source(MAIN_ROOT, "main.ast", "main", main)],
            ..Package::default()
        }],
        roots: vec![PathBuf::from(MAIN_ROOT)],
        git_roots: Vec::new(),
    };
    let messages = run(
        &mut world,
        &[
            initialize(),
            open(MAIN_ROOT, "main.ast", main),
            at(1, "textDocument/definition", (MAIN_ROOT, "main.ast"), 0, 44),
            at(2, "textDocument/hover", (MAIN_ROOT, "main.ast"), 0, 44),
            {
                let mut request = at(3, "textDocument/references", (MAIN_ROOT, "main.ast"), 0, 44);
                request["params"]["context"] = json!({ "includeDeclaration": true });
                request
            },
        ],
    );
    let definition = &answer(&messages, 1)["result"];
    assert!(
        definition["uri"]
            .as_str()
            .unwrap()
            .ends_with("/stdlib/core/array.ast"),
        "{definition}"
    );
    let hover = answer(&messages, 2)["result"]["contents"]["value"]
        .as_str()
        .unwrap();
    assert!(hover.contains("pub fn len"), "{hover}");
    assert!(
        !answer(&messages, 3)["result"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

// [PKG-24]
#[test]
fn renaming_in_a_workspace_package_changes_its_users_too() {
    let main = DEP_MAIN;
    let lib = LIB;
    let mut world = simple_world(main, lib);
    let mut rename = at(1, "textDocument/rename", (LIB_ROOT, "lib.ast"), 1, 8);
    rename["params"]["newName"] = json!("plus_one");
    let messages = run(
        &mut world,
        &[initialize(), open(LIB_ROOT, "lib.ast", lib), rename],
    );
    let answer = answer(&messages, 1);
    assert!(answer["error"].is_null(), "{answer}");
    let changes = answer["result"]["changes"].as_object().unwrap();
    let lib_uri = uri(LIB_ROOT, "lib.ast");
    let main_uri = uri(MAIN_ROOT, "main.ast");
    assert!(changes.contains_key(&lib_uri), "{changes:?}");
    assert_eq!(
        changes[&main_uri].as_array().unwrap().len(),
        2,
        "{changes:?}"
    );
}
