//! What stands around the types of a module: its imports, the names of types, and the description of
//! its file.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use asterion_spec::library::paths;

use crate::files::Files;
use crate::make::Module;
use crate::read::tree::File;
use crate::{describe, library, names};

/// What the code of a module needs to know.
pub(super) struct Writer<'files> {
    pub(super) files: &'files Files,
    /// What the types of this module are called.
    pub(super) types: names::Types,
    /// What the modules with other types are called here, by the paths of their files.
    modules: BTreeMap<&'files str, Other>,
    pub(super) out: String,
}

/// Another module that has types that this one uses.
pub(super) struct Other {
    /// The path after `import`.
    path: String,
    /// Its name in this module.
    name: String,
    types: names::Types,
}

/// The path of the module for a file: without its ending, and with names that the language has.
pub(crate) fn path_of(file: &str) -> String {
    let path = file.strip_suffix(".proto").unwrap_or(file);
    let parts: Vec<String> = path.split('/').map(names::snake).collect();
    let path = parts.join("/");
    // A module whose name ends like this is one with tests.
    if path.ends_with("_test") {
        format!("{path}_")
    } else {
        path
    }
}

/// The path of the module with the messages of a file.
fn module_of(file: &str) -> String {
    match library::known(file) {
        Some(known) => known.module().to_owned(),
        None => path_of(file),
    }
}

/// The name of the value with the description of a file.
pub(super) fn description_of(file: &str) -> String {
    let path = path_of(file);
    let name = path
        .rsplit_once('/')
        .map_or(path.as_str(), |(_, name)| name);
    format!("{name}_file")
}

/// The code of a module with the messages and services of these files.
pub(crate) fn module(path: &str, own: &[&File], files: &Files) -> Module {
    let mut writer = Writer {
        files,
        types: names::Types::of(own.iter().copied()),
        modules: others(path, own, files),
        out: String::new(),
    };
    writer.imports(own);
    for file in own {
        writer.messages(file);
        for service in &file.services {
            writer.service(file, service);
        }
    }
    for file in own {
        writer.implementations(file);
        writer.description(file);
    }
    Module {
        path: path.to_owned(),
        text: writer.out,
    }
}

/// The other modules that the files of a module use, with names that are all different.
fn others<'files>(path: &str, own: &[&File], files: &'files Files) -> BTreeMap<&'files str, Other> {
    let used: BTreeSet<&str> = own.iter().flat_map(|file| files.used_by(file)).collect();
    let mut given: BTreeMap<String, String> = BTreeMap::new();
    let taken = ["async", "coding", "encoding", "grpc", "proto", "stubs"];
    let mut taken: BTreeSet<String> = taken.map(str::to_owned).into();
    let mut others = BTreeMap::new();
    let of_files = files
        .all
        .iter()
        .filter(|file| used.contains(file.path.as_str()));
    for file in of_files {
        let module = module_of(&file.path);
        if module == path {
            continue;
        }
        let name = given.entry(module.clone()).or_insert_with(|| {
            let short = module
                .rsplit_once('/')
                .map_or(module.as_str(), |(_, name)| name);
            let name = if taken.contains(short) {
                module.replace('/', "_")
            } else {
                short.to_owned()
            };
            taken.insert(name.clone());
            name
        });
        let shared = library::known(&file.path).map(|known| library::imported_from(known.module()));
        let of_module = files.all.iter().filter(|other| {
            other.path == file.path
                || shared
                    .as_ref()
                    .is_some_and(|shared| shared.contains(&other.path.as_str()))
        });
        let other = Other {
            path: module,
            name: name.clone(),
            types: names::Types::of(of_module),
        };
        others.insert(file.path.as_str(), other);
    }
    others
}

impl Writer<'_> {
    pub(super) fn line(&mut self, text: &str) {
        self.out.push_str(text);
        self.out.push('\n');
    }

    /// Writes what a comment of a `.proto` file says, and then the lines of `more`.
    pub(super) fn comment(&mut self, comment: &[String], more: &[String]) {
        for line in comment.iter().chain(more) {
            // A sign that turns text around cannot be in code as it is (LEX-26).
            let mut shown = String::new();
            for sign in line.chars() {
                match sign {
                    '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {
                        shown.extend(sign.escape_unicode());
                    }
                    _ => shown.push(sign),
                }
            }
            let line = format!("/// {shown}");
            self.line(line.trim_end());
        }
    }

    fn imports(&mut self, own: &[&File]) {
        self.line("");
        let mut imports: BTreeSet<String> = self
            .modules
            .values()
            .map(|other| {
                if other.path.ends_with(&format!("/{}", other.name)) || other.path == other.name {
                    format!("import {}", other.path)
                } else {
                    format!("import {} as {}", other.path, other.name)
                }
            })
            .collect();
        let mut needs = |module: &str| imports.insert(format!("import {module}"));
        needs(paths::PROTO_CODING);
        if own.iter().any(|file| !file.messages.is_empty()) {
            needs(paths::ENCODING);
        }
        if own
            .iter()
            .any(|file| !file.messages.is_empty() || !file.enums.is_empty())
        {
            needs(paths::PROTO);
        }
        if own.iter().any(|file| !file.services.is_empty()) {
            needs(paths::GRPC);
            needs(paths::GRPC_STUBS);
            needs(&format!("{} with Async, CanRetry", paths::ASYNC));
        }
        for import in imports {
            self.line(&import);
        }
    }

    /// What a type is called in this module, by its whole name.
    pub(super) fn type_name(&self, whole: &str) -> String {
        if let Some(name) = self.types.get(whole) {
            return name.to_owned();
        }
        let other = self
            .files
            .of_type(whole)
            .and_then(|found| self.modules.get(found.path.as_str()));
        match other {
            Some(other) => {
                let name = other.types.get(whole).unwrap_or("Unknown");
                format!("{}.{name}", other.name)
            }
            None => "Unknown".to_owned(),
        }
    }

    /// Writes the description of a file.
    fn description(&mut self, file: &File) {
        let used = self.files.used_by(file);
        let imports: Vec<String> = used
            .into_iter()
            .map(|path| {
                let name = description_of(path);
                match self.modules.get(path) {
                    Some(other) => format!("{}.{name}", other.name),
                    None => name,
                }
            })
            .collect();
        let bytes = describe::base64(&describe::file(file, self.files));
        let name = description_of(&file.path);
        let imports = imports.join(", ");
        writeln!(
            self.out,
            "\n/// What `{}` says, for JSON and for tools.\npub let {name}: coding.File = \
             coding.file(\"{bytes}\", [{imports}])",
            file.path
        )
        .ok();
    }
}
