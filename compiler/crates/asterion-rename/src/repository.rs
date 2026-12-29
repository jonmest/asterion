//! All that is changed in a repository.

use std::collections::{BTreeMap, BTreeSet};

use asterion_compile::{Compilation, Indexed, Library, Origin, Package, PackageTarget, Source};
use asterion_diag::{Diagnostic, Severity};
use asterion_spec::SpecRule;

use crate::edits::{self, Changes};
use crate::new_library::NewLibrary;
use crate::places::Piece;
use crate::request::{Files, LIBRARY, Part, Renamed, Request, Result};
use crate::rewrite::{self, Renaming, Trees};
use crate::sources::{self, Program};
use crate::table::Table;

/// Documents that are made from the library.
const MADE: [&str; 2] = ["docs/4-library.md", "docs/6-pages.md"];

/// The line before each file of a program with several ones, in texts of tests.
const NEXT_FILE: &str = "//! file: ";

struct Repository<'data> {
    files: &'data Files,
    renaming: Renaming<'data>,
    changes: BTreeMap<String, Changes>,
    /// What cannot be compiled with the old library, so that nothing is known of its names.
    not_read: Vec<String>,
}

/// Changes the names in all files.
///
/// # Errors
/// If the table or a manifest cannot be read, or if the library itself has other files than the old
/// one.
pub fn rename(request: &Request) -> Result<Renamed> {
    let table = Table::parse(&request.table, &request.only)?;
    let old = Library::of(library_sources(&request.old));
    let new = NewLibrary::read(&library_sources(&request.new));
    let mut repository = Repository {
        files: &request.files,
        renaming: Renaming {
            old: &old,
            table: &table,
            new: &new,
            trees: &Trees::default(),
        },
        changes: BTreeMap::new(),
        not_read: Vec::new(),
    };
    if request.parts.contains(&Part::Programs) {
        repository.programs()?;
    }
    if request.parts.contains(&Part::Library) {
        repository.library()?;
    }
    repository.comments(&request.parts);
    let mut renamed = repository.finish();
    let unknown = table.unknown.iter();
    renamed
        .left
        .extend(unknown.map(|line| format!("for a person: {line}")));
    Ok(renamed)
}

/// The files of a library, with the paths that imports use.
fn library_sources(files: &Files) -> Vec<Source> {
    let sources = files.iter().map(|(path, text)| {
        let name = path.trim_end_matches(".ast");
        let name = name.strip_suffix("/lib").unwrap_or(name);
        Source {
            path: path.clone(),
            module: if name == "prelude" {
                name.to_owned()
            } else {
                format!("std/{name}")
            },
            text: text.clone(),
            origin: Origin::Source,
        }
    });
    sources.collect()
}

impl Repository<'_> {
    fn programs(&mut self) -> Result<()> {
        for program in sources::programs(self.files)? {
            self.program(program);
        }
        for path in sources::with_ending(self.files, "md") {
            if !MADE.contains(&path) {
                self.pieces(path, sources::of_document);
            }
        }
        for path in sources::with_ending(self.files, "rs") {
            if !path.ends_with("generated.rs") {
                self.pieces(path, sources::of_rust);
            }
        }
        for path in sources::with_ending(self.files, "txt") {
            if path.contains("/cases/") {
                self.pieces(path, sources::of_cases);
            }
        }
        Ok(())
    }

    /// The examples in comments.
    fn comments(&mut self, parts: &BTreeSet<Part>) {
        for path in sources::with_ending(self.files, "ast") {
            let part = match sources::below(path, LIBRARY) {
                Some(_) => Part::Library,
                None => Part::Programs,
            };
            if parts.contains(&part) {
                self.pieces(path, sources::of_comments);
            }
        }
    }

    fn program(&mut self, program: Program) {
        let compilation = compiled(self.renaming.old, program.packages);
        self.note_errors(&program.name, &compilation);
        for (id, file) in compilation.files.iter() {
            if !compilation.is_library(id) {
                let found = rewrite::changes(self.renaming, &compilation, id);
                self.add(file.path(), found, &Some);
            }
        }
    }

    /// The library itself, which still has its old content.
    fn library(&mut self) -> Result<()> {
        let files = self.files.iter().filter_map(|(path, text)| {
            let name = sources::below(path, LIBRARY)?;
            let is_code = sources::with_ending(self.files, "ast").any(|other| other == path);
            is_code.then(|| (name.to_owned(), text.clone()))
        });
        let sources = library_sources(&files.collect());
        let Some(compilation) = self.renaming.old.analyze(sources, Indexed::All) else {
            return Err("the library has other files than the old one: change it first".into());
        };
        self.note_errors(LIBRARY, &compilation);
        for (id, file) in compilation.files.iter() {
            let path = format!("{LIBRARY}/{}", file.path().trim_start_matches("std/"));
            let found = rewrite::changes(self.renaming, &compilation, id);
            self.add(&path, found, &Some);
        }
        Ok(())
    }

    /// The code inside of another file.
    fn pieces(&mut self, path: &str, read: fn(&str) -> Vec<Piece>) {
        let text = self.files.get(path).map_or("", String::as_str);
        for piece in read(text) {
            // Most texts have no name of the library that has another name now.
            if self.can_change(&piece.code) {
                self.piece(path, text, &sources::as_module(piece));
            }
        }
    }

    fn can_change(&self, code: &str) -> bool {
        let words = code.split(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_');
        let words: BTreeSet<_> = words.collect();
        words.iter().any(|word| self.renaming.table.has_word(word))
    }

    fn piece(&mut self, path: &str, text: &str, piece: &Piece) {
        let (files, offsets) = files_of(&piece.code);
        let compilation = compiled(
            self.renaming.old,
            vec![sources::of_sources(files, &[PackageTarget::Native])],
        );
        if let Some(at) = (0..piece.code.len()).find_map(|at| piece.place(at)) {
            self.note_errors(
                &format!("{path}:{}", edits::line_of(text, at)),
                &compilation,
            );
        }
        let own = compilation.files.iter();
        let own = own.filter(|(id, _)| !compilation.is_library(*id));
        for (id, file) in own {
            let Some(offset) = offsets.get(file.path()) else {
                continue;
            };
            let mut found = rewrite::changes(self.renaming, &compilation, id);
            for edit in &mut found.edits {
                edit.text = piece.written(&edit.text);
            }
            self.add(path, found, &|at| piece.place(offset + at));
        }
    }

    fn add(&mut self, path: &str, found: Changes, place: &dyn Fn(usize) -> Option<usize>) {
        if !found.edits.is_empty() || !found.notes.is_empty() {
            let changes = self.changes.entry(path.to_owned()).or_default();
            changes.add(found, place);
        }
    }

    /// Notes the first mistake that hides what names stand for. Many programs of tests have one on
    /// purpose.
    fn note_errors(&mut self, name: &str, compilation: &Compilation) {
        let error = errors(compilation).find(|diagnostic| {
            let rule = diagnostic.report().rule().map_or("", |rule| rule.id());
            let is_syntax = rule.starts_with("GRM-") || rule.starts_with("LEX-");
            is_syntax || matches!(rule, "MOD-08" | "MOD-24" | "PKG-03")
        });
        self.not_read
            .extend(error.map(|error| format!("{name}: {}", error.report().message())));
    }

    fn finish(self) -> Renamed {
        let mut renamed = Renamed::default();
        for (path, mut changes) in self.changes {
            let text = self.files.get(&path).map_or("", String::as_str);
            if sources::with_ending(self.files, "ast").any(|other| other == path) {
                changes.mark(text);
            }
            let new = changes.applied(text);
            let left = changes.notes.iter().map(|note| {
                let line = edits::line_of(text, note.at);
                format!("for a person: {path}:{line}: {}", note.text)
            });
            renamed.left.extend(left);
            if new != text {
                renamed.files.insert(path, new);
            }
        }
        let not_read = self.not_read.iter();
        renamed
            .left
            .extend(not_read.map(|line| format!("not read: {line}")));
        renamed
    }
}

/// A program, for the target that it needs.
fn compiled(library: &Library, packages: Vec<Package>) -> Compilation {
    let compilation = asterion_compile::analyze(library, packages.clone());
    let is_for_pages =
        errors(&compilation).any(|found| found.report().rule() == Some(SpecRule::PKG_03));
    if !is_for_pages {
        return compilation;
    }
    let packages = packages.into_iter().map(|mut package| {
        package.targets.targets = vec![PackageTarget::Browser];
        package
    });
    let for_pages = asterion_compile::analyze(library, packages.collect());
    if errors(&for_pages).count() < errors(&compilation).count() {
        for_pages
    } else {
        compilation
    }
}

fn errors(compilation: &Compilation) -> impl Iterator<Item = &Diagnostic> {
    let all = compilation.diagnostics.iter();
    all.filter(|diagnostic| diagnostic.severity() != Severity::Warning)
}

/// The files of a text, and where the content of each begins.
fn files_of(code: &str) -> (Vec<Source>, BTreeMap<String, usize>) {
    let mut files = Vec::new();
    let mut offsets = BTreeMap::new();
    let mut add = |module: &str, start: usize, end: usize| {
        let path = format!("{module}.ast");
        offsets.insert(path.clone(), start);
        files.push(Source {
            path,
            module: module.to_owned(),
            text: code.get(start..end).unwrap_or_default().to_owned(),
            origin: Origin::Source,
        });
    };
    let mut module = "main".to_owned();
    let mut start = 0;
    let mut at = 0;
    for line in code.split_inclusive('\n') {
        if let Some(name) = line.strip_prefix(NEXT_FILE) {
            if !code.get(start..at).unwrap_or_default().trim().is_empty() {
                add(&module, start, at);
            }
            name.trim().clone_into(&mut module);
            start = at + line.len();
        }
        at += line.len();
    }
    add(&module, start, at);
    (files, offsets)
}
