//! A workspace in memory, a place in it that is marked with `^` before it, and an editor that
//! applies what the server answers.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use asterion_compile::{Dependency, Library, Origin, Package, Source, Used};
use asterion_lsp::{Host, Loaded, Role, Unreadable};
use serde_json::{Value, json};

use crate::memory;

thread_local! {
    static LIBRARY: Library = Library::new();
}

/// A package, and the names of those that it uses.
#[derive(Clone)]
pub(super) struct Member {
    pub(super) name: &'static str,
    pub(super) uses: &'static [&'static str],
    pub(super) files: Vec<File>,
}

/// A file of a package.
#[derive(Clone)]
pub(super) struct File {
    /// The path of its module, or of the file `lib` in a folder, as `yaml/lib`.
    module: String,
    text: String,
}

/// Why the server refuses a rename, in the words that the editor shows.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Refused(pub(super) String);

/// All packages, with the marked place.
#[derive(Clone)]
pub(super) struct World {
    members: Vec<Member>,
    marked: Option<Marked>,
}

#[derive(Clone)]
struct Marked {
    path: String,
    line: usize,
    column: usize,
}

pub(super) fn member(
    name: &'static str,
    uses: &'static [&'static str],
    files: &[(&str, &str)],
) -> Member {
    let files = files.iter().map(|(module, text)| File {
        module: (*module).to_owned(),
        text: (*text).to_owned(),
    });
    Member {
        name,
        uses,
        files: files.collect(),
    }
}

fn path(member: &str, module: &str) -> String {
    format!("/work/{member}/src/{module}.ast")
}

fn uri(path: &str) -> String {
    format!("file://{path}")
}

impl World {
    pub(super) fn new(members: &[Member]) -> Self {
        let mut members = members.to_vec();
        let mut marked = None;
        for member in &mut members {
            for File { module, text } in &mut member.files {
                let Some(at) = text.find('^') else { continue };
                text.remove(at);
                let before = text.get(..at).unwrap();
                marked = Some(Marked {
                    path: path(member.name, module),
                    line: before.matches('\n').count(),
                    column: before.len() - before.rfind('\n').map_or(0, |end| end + 1),
                });
            }
        }
        Self { members, marked }
    }

    /// One package with one file.
    pub(super) fn file(text: &str) -> Self {
        Self::new(&[member("shop", &[], &[("main", text)])])
    }

    fn marked(&self) -> &Marked {
        self.marked.as_ref().expect("a place is marked with `^`")
    }

    /// The parameters of a question about the marked place.
    pub(super) fn place(&self) -> Value {
        let marked = self.marked();
        let position = json!({ "line": marked.line, "character": marked.column });
        json!({
            "textDocument": { "uri": uri(&marked.path) },
            "position": position,
            "range": { "start": position, "end": position },
            "context": { "includeDeclaration": true, "diagnostics": [] },
        })
    }

    /// Opens the file with the mark, or the first one, and asks one question.
    pub(super) fn ask(&self, method: &str, params: &Value) -> Value {
        let request = memory::request(1, method, params);
        let messages = self.session(&[self.open_marked(), request]);
        memory::answer(&messages, 1).clone()
    }

    fn open_marked(&self) -> Value {
        let first = || {
            let member = &self.members[0];
            path(member.name, &member.files[0].module)
        };
        let path = self
            .marked
            .as_ref()
            .map_or_else(first, |marked| marked.path.clone());
        self.open(&path)
    }

    pub(super) fn open(&self, path: &str) -> Value {
        let document = json!({ "uri": uri(path), "languageId": "asterion", "version": 1, "text": self.text(path) });
        memory::notification("textDocument/didOpen", &json!({ "textDocument": document }))
    }

    pub(super) fn text(&self, wanted: &str) -> &str {
        let files = self.members.iter().flat_map(|member| {
            let files = member.files.iter();
            files.map(|file| (path(member.name, &file.module), &file.text))
        });
        let mut files = files.filter(|(path, _)| path == wanted);
        files.next().expect("the file is there").1
    }

    /// Everything that the server says to these messages. The editor can rename files.
    pub(super) fn session(&self, messages: &[Value]) -> Vec<Value> {
        let capabilities = json!({
            "general": { "positionEncodings": ["utf-8"] },
            "workspace": { "workspaceEdit": { "resourceOperations": ["rename"] } },
        });
        let params = json!({ "capabilities": capabilities });
        let first = memory::request(0, "initialize", &params);
        let mut input = Vec::new();
        for message in [first].iter().chain(messages) {
            let body = message.to_string();
            input.extend(format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes());
        }
        let mut output = Vec::new();
        let host = &mut self.clone();
        LIBRARY
            .with(|library| asterion_lsp::serve(input.as_slice(), &mut output, host, library))
            .unwrap();
        memory::read_all(&output)
    }

    /// The marked place with the name `new_name`: every changed file, or why it is refused.
    pub(super) fn renamed(&self, new_name: &str) -> Result<Self, Refused> {
        let mut params = self.place();
        params["newName"] = json!(new_name);
        let answer = self.ask("textDocument/rename", &params);
        match answer["error"]["message"].as_str() {
            Some(message) => Err(Refused(message.to_owned())),
            None => Ok(self.with(&answer["result"])),
        }
    }

    /// All files after a change as the protocol writes it.
    pub(super) fn with(&self, edit: &Value) -> Self {
        let mut changed = self.clone();
        let mut edits: BTreeMap<String, Value> = BTreeMap::new();
        let mut moved: BTreeMap<String, String> = BTreeMap::new();
        for (uri, changes) in edit["changes"].as_object().into_iter().flatten() {
            edits.insert(uri.clone(), changes.clone());
        }
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        for change in edit["documentChanges"].as_array().into_iter().flatten() {
            if change["kind"] == "rename" {
                moved.insert(text(&change["oldUri"]), text(&change["newUri"]));
            } else {
                edits.insert(
                    text(&change["textDocument"]["uri"]),
                    change["edits"].clone(),
                );
            }
        }
        for member in &mut changed.members {
            let start = format!("file:///work/{}/src/", member.name);
            for File { module, text } in &mut member.files {
                let own = uri(&path(member.name, module));
                if let Some(edits) = edits.remove(&own) {
                    *text = applied(text, edits.as_array().unwrap());
                }
                // A folder takes its files along.
                let new = moved.iter().find_map(|(from, to)| {
                    let below = own.strip_prefix(from)?;
                    (below.is_empty() || below.starts_with('/')).then(|| format!("{to}{below}"))
                });
                if let Some(new) = new {
                    let new = new.strip_prefix(&start).unwrap();
                    *module = new.strip_suffix(".ast").unwrap().to_owned();
                }
            }
        }
        assert!(edits.is_empty(), "changes of other files: {edits:?}");
        changed.marked = None;
        changed
    }

    /// All files after an item of completion was chosen: it replaces the letters before the marked
    /// place and after it, and its other edits are made as well.
    pub(super) fn chosen(&self, item: &Value) -> Self {
        let marked = self.marked();
        let text = item["insertText"].as_str().or(item["label"].as_str());
        let source = self.text(&marked.path);
        let line = source.lines().nth(marked.line).unwrap();
        let (before, after) = line.split_at(marked.column);
        let is_other = |letter: char| !letter.is_alphanumeric() && letter != '_';
        let start = before.rfind(is_other).map_or(0, |at| at + 1);
        let end = before.len() + after.find(is_other).unwrap_or(after.len());
        let range = json!({
            "start": { "line": marked.line, "character": start },
            "end": { "line": marked.line, "character": end },
        });
        let mut edits = vec![json!({ "range": range, "newText": text })];
        edits.extend(
            item["additionalTextEdits"]
                .as_array()
                .into_iter()
                .flatten()
                .cloned(),
        );
        self.with(&json!({ "changes": { uri(&marked.path): edits } }))
    }

    /// The text of a module after a change.
    pub(super) fn module(&self, member: &str, module: &str) -> &str {
        self.text(&path(member, module))
    }

    /// The errors and warnings of every package.
    pub(super) fn problems(&self) -> Vec<String> {
        let mut found = Vec::new();
        for member in &self.members {
            let messages = self.session(&[self.open(&path(member.name, &member.files[0].module))]);
            for (uri, diagnostics) in memory::published(&messages) {
                let shown = diagnostics.iter().filter(|shown| shown["severity"] != 4);
                found.extend(shown.map(|shown| format!("{uri}: {}", shown["message"])));
            }
        }
        found
    }

    /// Checks that no package has an error or a warning.
    pub(super) fn is_right(&self) {
        let problems = self.problems();
        assert!(problems.is_empty(), "{problems:#?}");
    }
}

/// The text after its edits, whose positions count bytes.
pub(super) fn applied(text: &str, edits: &[Value]) -> String {
    let offset = |position: &Value| {
        let line = usize::try_from(position["line"].as_u64().unwrap()).unwrap();
        let column = usize::try_from(position["character"].as_u64().unwrap()).unwrap();
        let start: usize = text.split_inclusive('\n').take(line).map(str::len).sum();
        start + column
    };
    let edits = edits.iter().map(|edit| {
        let range = offset(&edit["range"]["start"])..offset(&edit["range"]["end"]);
        (range, edit["newText"].as_str().unwrap())
    });
    let mut edits: Vec<_> = edits.collect();
    edits.sort_by_key(|(range, _)| range.start);
    let mut changed = text.to_owned();
    for (range, new) in edits.into_iter().rev() {
        changed.replace_range(range, new);
    }
    changed
}

impl Host for World {
    fn packages(&mut self, wanted: &Path) -> Result<Loaded, Unreadable> {
        let root = |member: &Member| PathBuf::from(format!("/work/{}", member.name));
        let mut all = self.members.iter();
        let first = all.position(|member| wanted.starts_with(root(member)));
        let Some(first) = first else {
            return Err(Unreadable::Packages("no package".to_owned()));
        };
        // The package itself comes first, and then those that it uses, also through others.
        let mut order = vec![first];
        let mut next = 0;
        while let Some(member) = order.get(next).map(|at| &self.members[*at]) {
            for name in member.uses {
                let used = self.members.iter().position(|other| other.name == *name);
                let used = used.expect("the package is there");
                if !order.contains(&used) {
                    order.push(used);
                }
            }
            next += 1;
        }
        let packages = order.iter().map(|at| {
            let member = &self.members[*at];
            let is_first = *at == first;
            // As from the disk: the test files of other packages are not read.
            let files = member.files.iter();
            let files = files.filter(|file| is_first || !file.module.ends_with("_test"));
            let dependencies = member.uses.iter().map(|name| Dependency {
                name: (*name).to_owned(),
                package: order
                    .iter()
                    .position(|at| self.members[*at].name == *name)
                    .unwrap(),
                used: Used::Everywhere,
            });
            Package {
                name: Some(member.name.to_owned()),
                dependencies: dependencies.collect(),
                sources: files
                    .map(|file| Source {
                        path: path(member.name, &file.module),
                        module: asterion_compile::module_of_path(&format!("{}.ast", file.module)),
                        text: file.text.clone(),
                        origin: Origin::Source,
                    })
                    .collect(),
                ..Package::default()
            }
        });
        Ok(Loaded {
            root: root(&self.members[first]),
            packages: packages.collect(),
            role: Role::Program,
        })
    }

    fn real_path(&mut self, path: &Path) -> PathBuf {
        path.to_owned()
    }

    fn library_folder(&mut self) -> Option<PathBuf> {
        Some(PathBuf::from(memory::LIBRARY_FOLDER))
    }

    fn workspace_files(&mut self, wanted: &Path) -> Vec<PathBuf> {
        let roots = self
            .members
            .iter()
            .map(|member| PathBuf::from(format!("/work/{}", member.name)));
        let others = roots.filter(|root| !wanted.starts_with(root));
        others.map(|root| root.join("asterion.toml")).collect()
    }
}
