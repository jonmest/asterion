//! Every place that uses a declaration, in all packages of the workspace. The list of uses and
//! renaming both come from here, so that one never leaves out what the other has.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use asterion_compile::{Audience, Compilation, Declared, Use};
use asterion_span::{TextRange, TextSize};

use crate::host::Host;
use crate::text::{self, Encoding, Range};
use crate::workspace::{Analyzed, Around, Program, Workspace};

/// A declaration, as every analysis knows it: the numbers of files are different in each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) declared: Declared,
    /// The file that has it.
    pub(crate) path: String,
    /// The packages whose code can use it, by a file in each.
    packages: Vec<PathBuf>,
}

/// A place that uses a declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    /// The file.
    pub(crate) path: String,
    /// Its text.
    pub(crate) source: Arc<str>,
    /// Where the name is.
    pub(crate) name: TextRange,
    /// The same for the editor.
    pub(crate) range: Range,
    /// What another name replaces: the name, and the colon after it in `move(to:)`.
    pub(crate) replaced: TextRange,
    pub(crate) found: Use,
    /// Whether it is the declaration itself.
    pub(crate) is_declaration: bool,
}

/// The declaration that the name at a place stands for.
pub(crate) fn target(
    analyzed: &Analyzed<'_>,
    offset: TextSize,
    around: &mut Around<'_, impl Host>,
) -> Option<Target> {
    let compilation = analyzed.compilation;
    let declared = compilation.declared(analyzed.library(around.library), analyzed.file, offset)?;
    let asking = PathBuf::from(compilation.files[analyzed.file].path());
    let path = compilation.files[declared.place.file].path().to_owned();
    let mut packages = vec![asking.clone()];
    if !compilation.is_library(declared.place.file) {
        let own = PathBuf::from(&path);
        // The package that has it can use it in its tests, which only its own analysis has.
        packages.push(own.clone());
        if declared.audience == Audience::Everywhere {
            packages.extend(around.host.workspace_files(&own));
            packages.extend(around.host.workspace_files(&asking));
        }
    }
    Some(Target {
        declared,
        path,
        packages,
    })
}

/// The places in `programs` that use the declaration, in the order of the files and their text.
pub(crate) fn of(
    programs: &[Program<'_>],
    target: &Target,
    around: &Around<'_, impl Host>,
) -> Vec<Place> {
    let mut seen = BTreeSet::new();
    let mut places = Vec::new();
    for program in programs {
        let compilation = program.compilation();
        let library = program.compiled().library(around.library);
        for (file, source) in compilation.files.iter() {
            if compilation.is_library(file) || !seen.insert(source.path().to_owned()) {
                continue;
            }
            let text: Arc<str> = source.text().into();
            for found in compilation.uses_in(library, file) {
                if is_about(compilation, target, &found) {
                    places.push(place(source.path(), &text, found, around.encoding));
                }
            }
        }
    }
    for place in &mut places {
        place.is_declaration =
            place.path == target.path && place.name == target.declared.place.range;
    }
    places.sort_by(|left, right| {
        let start = |place: &Place| place.name.start();
        left.path
            .cmp(&right.path)
            .then_with(|| start(left).cmp(&start(right)))
    });
    places
}

impl Target {
    /// The packages whose code can use the declaration.
    pub(crate) fn programs<'workspace>(
        &self,
        workspace: &'workspace Workspace,
        around: &mut Around<'_, impl Host>,
    ) -> Vec<Program<'workspace>> {
        workspace.programs(&self.packages, &self.declared.name, around)
    }
}

/// Whether a name stands for the declaration.
fn is_about(compilation: &Compilation, target: &Target, found: &Use) -> bool {
    found.place.range == target.declared.place.range
        && compilation.files[found.place.file].path() == target.path
}

fn place(path: &str, source: &Arc<str>, found: Use, encoding: Encoding) -> Place {
    Place {
        path: path.to_owned(),
        source: Arc::clone(source),
        name: found.range,
        range: text::range(source.as_ref(), found.range, encoding),
        replaced: replaced(source, &found),
        found,
        is_declaration: false,
    }
}

fn replaced(source: &str, found: &Use) -> TextRange {
    let after = source.get(usize::from(found.range.end())..);
    let colon = after.filter(|_| found.takes_colon());
    let colon = colon.and_then(|after| after.find(':'));
    let end = colon.and_then(|colon| TextSize::try_from(colon + 1).ok());
    let end = found.range.end() + end.unwrap_or_default();
    TextRange::new(found.range.start(), end)
}
