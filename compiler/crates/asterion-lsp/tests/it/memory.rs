//! A package in memory, and a session with the server about it.

use std::path::{Path, PathBuf};

use asterion_compile::{Library, Origin, Package, Source};
use asterion_lsp::{Ending, Host, Loaded, Role, Unreadable};
use serde_json::{Value, json};

thread_local! {
    static LIBRARY: Library = Library::new();
}

/// The folder of the package.
pub(crate) const ROOT: &str = "/work/shop";

/// A file of the package in memory.
pub(crate) struct File {
    /// The path in the package, such as `src/main.ast`.
    path: String,
    text: String,
}

/// A package whose files are in memory.
pub(crate) struct Memory {
    files: Vec<File>,
    /// How often the packages were read.
    pub(crate) reads: usize,
}

impl Memory {
    pub(crate) fn new(files: &[(&str, &str)]) -> Self {
        let files = files.iter().map(|(path, text)| File {
            path: (*path).to_owned(),
            text: (*text).to_owned(),
        });
        Self {
            files: files.collect(),
            reads: 0,
        }
    }
}

impl Host for Memory {
    fn packages(&mut self, path: &Path) -> Result<Loaded, Unreadable> {
        self.reads += 1;
        if path.starts_with(LIBRARY_FOLDER) {
            return Ok(library(LIBRARY_FOLDER, Role::LibraryCopy, &[]));
        }
        if !path.starts_with(ROOT) {
            return Err(Unreadable::Packages(format!(
                "{}: no package",
                path.display()
            )));
        }
        let sources = self.files.iter().map(|file| Source {
            path: format!("{ROOT}/{}", file.path),
            module: file
                .path
                .trim_start_matches("src/")
                .trim_end_matches(".ast")
                .to_owned(),
            text: file.text.clone(),
            origin: Origin::Source,
        });
        let package = Package {
            sources: sources.collect(),
            ..Package::default()
        };
        Ok(Loaded {
            root: PathBuf::from(ROOT),
            packages: vec![package],
            role: Role::Program,
        })
    }

    fn real_path(&mut self, path: &Path) -> PathBuf {
        path.to_owned()
    }

    fn library_folder(&mut self) -> Option<PathBuf> {
        Some(PathBuf::from(LIBRARY_FOLDER))
    }
}

/// Where the sources of the standard library are said to be. Nothing is written there.
pub(crate) const LIBRARY_FOLDER: &str = "/cache/asterion/0.0.0-test/stdlib";

/// The standard library in `folder`, where the modules in `other` have another text. Those without
/// one are left out.
pub(crate) fn library(folder: &str, role: Role, other: &[(&str, Option<String>)]) -> Loaded {
    let sources = asterion_compile::library().filter_map(|(module, text)| {
        let changed = other.iter().find(|(name, _)| *name == module);
        let text = changed.map_or_else(|| Some(text.to_owned()), |(_, text)| text.clone())?;
        let path = asterion_lsp::library_file(Path::new(folder), module);
        Some(Source {
            path: path.to_string_lossy().into_owned(),
            module: module.to_owned(),
            text,
            origin: Origin::Source,
        })
    });
    let package = Package {
        sources: sources.collect(),
        ..Package::default()
    };
    Loaded {
        root: PathBuf::from(folder),
        packages: vec![package],
        role,
    }
}

/// The address of a file of the package.
pub(crate) fn uri(path: &str) -> String {
    format!("file://{ROOT}/{path}")
}

/// The messages of a session: everything is sent at once, so that the server sees each message
/// waiting behind the one before.
pub(crate) fn session(host: &mut impl Host, messages: &[Value]) -> (Vec<Value>, Ending) {
    let mut input = Vec::new();
    for message in messages {
        let body = message.to_string();
        input.extend(format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes());
    }
    let mut output = Vec::new();
    let ending =
        LIBRARY.with(|library| asterion_lsp::serve(input.as_slice(), &mut output, host, library));
    (read_all(&output), ending.unwrap())
}

/// The messages in what the server wrote.
pub(crate) fn read_all(mut output: &[u8]) -> Vec<Value> {
    let mut messages = Vec::new();
    while !output.is_empty() {
        let text = String::from_utf8_lossy(output);
        let (header, _) = text.split_once("\r\n\r\n").unwrap();
        let length: usize = header
            .strip_prefix("Content-Length: ")
            .unwrap()
            .parse()
            .unwrap();
        let start = header.len() + 4;
        messages.push(serde_json::from_slice(&output[start..start + length]).unwrap());
        output = &output[start + length..];
    }
    messages
}

pub(crate) fn initialize(encodings: &[&str]) -> Value {
    let capabilities = json!({ "general": { "positionEncodings": encodings } });
    json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "capabilities": capabilities } })
}

pub(crate) fn notification(method: &str, params: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "method": method, "params": params })
}

pub(crate) fn request(id: i64, method: &str, params: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

pub(crate) fn open(path: &str, text: &str) -> Value {
    let document =
        json!({ "uri": uri(path), "languageId": "asterion", "version": 1, "text": text });
    notification("textDocument/didOpen", &json!({ "textDocument": document }))
}

pub(crate) fn change(path: &str, text: &str) -> Value {
    let params = json!({
        "textDocument": { "uri": uri(path), "version": 2 },
        "contentChanges": [{ "text": text }],
    });
    notification("textDocument/didChange", &params)
}

/// A request about a place in a file.
pub(crate) fn at(id: i64, method: &str, path: &str, line: u32, character: u32) -> Value {
    let params = json!({
        "textDocument": { "uri": uri(path) },
        "position": { "line": line, "character": character },
    });
    request(id, method, &params)
}

/// The answer to the request with the number `id`.
pub(crate) fn answer(messages: &[Value], id: i64) -> &Value {
    let mut answers = messages.iter().filter(|message| message["id"] == json!(id));
    answers
        .next()
        .unwrap_or_else(|| panic!("no answer to {id} in {messages:#?}"))
}

/// The diagnostics that were published, in order, as `(address, diagnostics)`.
pub(crate) fn published(messages: &[Value]) -> Vec<(String, Vec<Value>)> {
    let published = messages
        .iter()
        .filter(|message| message["method"] == "textDocument/publishDiagnostics");
    let published = published.map(|message| {
        let params = &message["params"];
        let diagnostics = params["diagnostics"].as_array().unwrap().clone();
        (params["uri"].as_str().unwrap().to_owned(), diagnostics)
    });
    published.collect()
}

pub(crate) fn shutdown_and_exit(id: i64) -> [Value; 2] {
    [
        request(id, "shutdown", &Value::Null),
        json!({ "jsonrpc": "2.0", "method": "exit" }),
    ]
}
