//! Compiles a program with changes that should not change what it means, and compares the two.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use asterion_compile::{Compilation, Library};
use asterion_diag::{Diagnostic, Severity};
use asterion_span::{FileId, TextRange, TextSize};

use crate::diagnostics;
use crate::host::{Host, Loaded};
use crate::renaming::edits::{Edits, Part, Spot};
use crate::renaming::moving;
use crate::renaming::rename::Refusal;
use crate::workspace::{Around, Depth, Document, Program, Workspace};

/// Checks that every name of the program still stands for the same declaration after the changes,
/// and that there is no new error.
pub(crate) fn check(
    workspace: &Workspace,
    program: &Program<'_>,
    edits: &Edits,
    around: &Around<'_, impl Host>,
) -> Result<(), Refusal> {
    let before = program.compilation();
    let Some(after) = changed(workspace, &program.loaded, edits, around) else {
        return Ok(());
    };
    for (file, source) in before.files.iter() {
        let path = edits.path_of(source.path());
        let mut files = after.files.iter();
        if !before.is_library(file)
            && let Some((new, _)) = files.find(|(_, new)| new.path() == path)
        {
            let files = Same {
                before: file,
                after: new,
            };
            same_names(before, &after, edits, files, around.library)?;
        }
    }
    no_new_error(before, &after, edits)
}

/// A program with the changes. `None` if they change nothing of it.
fn changed(
    workspace: &Workspace,
    loaded: &Loaded,
    edits: &Edits,
    around: &Around<'_, impl Host>,
) -> Option<Compilation> {
    let mut loaded = loaded.clone();
    let mut instead = Vec::new();
    for package in &mut loaded.packages {
        for source in &mut package.sources {
            let text = edits.text_of(&source.path);
            let path = edits.path_of(&source.path);
            if text.is_none() && path == source.path {
                continue;
            }
            let now = || {
                workspace
                    .text_at(Path::new(&source.path))
                    .map(str::to_owned)
            };
            let text = text.or_else(now).unwrap_or_else(|| source.text.clone());
            if let Some(module) = moving::module_after(source, &path) {
                source.module = module;
            }
            source.path.clone_from(&path);
            instead.push(Document {
                path: PathBuf::from(path),
                text,
            });
        }
    }
    let is_changed = !instead.is_empty();
    is_changed.then(|| {
        let compiled = workspace.analyze(loaded, &instead, Depth::Changed, around);
        compiled.compilation
    })
}

/// A file, in the program before and after the changes.
#[derive(Clone, Copy)]
struct Same {
    before: FileId,
    after: FileId,
}

fn same_names(
    before: &Compilation,
    after: &Compilation,
    edits: &Edits,
    file: Same,
    library: &Library,
) -> Result<(), Refusal> {
    let mut meanings = BTreeMap::new();
    for found in after.uses_in(library, file.after) {
        let place = Spot {
            path: after.files[found.place.file].path().to_owned(),
            start: found.place.range.start(),
            length: found.place.range.len(),
        };
        meanings.insert((found.range.start(), found.is_second()), place);
    }
    let path = before.files[file.before].path();
    for found in before.uses_in(library, file.before) {
        let part = if found.is_second() {
            Part::Second
        } else {
            Part::First
        };
        let now = edits.after(path, found.range, part);
        let declared = before.files[found.place.file].path();
        // The variable in `Point { x }` comes second where a field gets another name.
        let place = edits.after(declared, found.place.range, Part::Second);
        // Where the two names were one before, each stands alone now.
        let as_second = meanings.get(&(now.start, true));
        let as_second = as_second.filter(|_| found.is_second());
        let meaning = as_second.or_else(|| meanings.get(&(now.start, false)));
        if meaning.is_some_and(|meaning| *meaning != place) {
            let start = usize::from(now.start);
            let text = after.files[file.after].text();
            let name = text.get(start..start + usize::from(now.length));
            return Err(Refusal::Meaning {
                name: name.unwrap_or_default().to_owned(),
                place: shown(after, &now.path, now.start),
            });
        }
    }
    Ok(())
}

fn no_new_error(before: &Compilation, after: &Compilation, edits: &Edits) -> Result<(), Refusal> {
    let known: BTreeSet<_> = errors(before)
        .map(|(diagnostic, path, start)| {
            let now = edits.after(&path, TextRange::empty(start), Part::First);
            (rule(diagnostic), now.path, now.start)
        })
        .collect();
    for (diagnostic, path, start) in errors(after) {
        if !known.contains(&(rule(diagnostic), path.clone(), start)) {
            return Err(Refusal::Error {
                message: diagnostic.report().message().to_owned(),
                place: shown(after, &path, start),
            });
        }
    }
    Ok(())
}

/// The errors of a program with their places.
fn errors(compilation: &Compilation) -> impl Iterator<Item = (&Diagnostic, String, TextSize)> {
    let all = compilation.diagnostics.iter();
    let errors = all.filter(|diagnostic| diagnostic.severity() != Severity::Warning);
    errors.filter_map(|diagnostic| {
        let span = diagnostics::place(compilation, diagnostic.report().location())?;
        let path = compilation.files[span.file].path().to_owned();
        Some((diagnostic, path, span.range.start()))
    })
}

fn rule(diagnostic: &Diagnostic) -> Option<&'static str> {
    let rule = diagnostic.report().rule()?;
    Some(rule.id())
}

/// A place as a person reads it: the last parts of the path, and the line.
fn shown(compilation: &Compilation, path: &str, start: TextSize) -> String {
    const PARTS: usize = 3;
    let mut files = compilation.files.iter();
    let line = files
        .find(|(_, file)| file.path() == path)
        .map_or(1, |(_, file)| file.line_column(start).line);
    let parts: Vec<_> = path.split(['/', '\\']).collect();
    let last = parts.get(parts.len().saturating_sub(PARTS)..);
    format!("{}:{line}", last.unwrap_or_default().join("/"))
}
