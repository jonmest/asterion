//! Modules that an import could not tell from something else.

use std::collections::BTreeMap;

use asterion_diag::{Diagnostics, Location, Report};
use asterion_span::{Span, TextRange};
use asterion_spec::SpecRule;

use crate::files::{File, Origin};
use crate::project::Project;

/// Reports every module that an import could not tell from a dependency or the standard
/// library (PKG-05).
pub(crate) fn of(project: &Project<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    for link in &project.packages {
        let files = project.others.iter();
        let files = files.filter(|file| file.package == link.package);
        for file in files {
            let first = file.module.split_once('/');
            let first = first.map_or(&*file.module, |(first, _)| first);
            let mut dependencies = link.dependencies.iter();
            let dependency = dependencies.any(|dependency| dependency.name == first);
            if !dependency && first != "std" {
                continue;
            }
            let place = Location::Text(Span {
                file: file.id,
                range: TextRange::default(),
            });
            let (message, note) = if dependency {
                let message =
                    format!("the module `{first}` has the same name as the dependency `{first}`");
                (message, "give one of the two another name")
            } else {
                let message =
                    format!("the module `{first}` has the same name as the standard library");
                (message, "give the module another name")
            };
            let report = Report::new(SpecRule::PKG_05, place, message);
            diagnostics.error(report.note(note));
        }
    }
    diagnostics
}

/// Reports files that are the same module, such as `yaml.ast` and `yaml/lib.ast` (MOD-01). `None` if
/// there are none. Until one of them is gone, nobody knows what the module has.
pub(crate) fn of_files(project: &Project<'_>) -> Option<Diagnostics> {
    let mut diagnostics = Diagnostics::default();
    let mut found: BTreeMap<_, &File> = BTreeMap::new();
    let files = project.others.iter();
    let mut files: Vec<_> = files
        .filter(|file| file.origin != Origin::Example)
        .collect();
    // The order of a folder on the disk says nothing.
    files.sort_by_key(|file| &file.shown);
    for file in files {
        let Some(first) = found.insert((file.package, &file.module), file) else {
            continue;
        };
        let place = Location::Text(Span {
            file: file.id,
            range: TextRange::default(),
        });
        let message = format!(
            "`{}` and `{}` are both the module `{}`",
            first.shown, file.shown, file.module
        );
        let report = Report::new(SpecRule::MOD_01, place, message);
        diagnostics.error(report.note(
            "a file `lib.ast` is the module of its folder: move what the other file has into it, \
             or give one of the two another name",
        ));
    }
    let has_problems = diagnostics.iter().next().is_some();
    has_problems.then_some(diagnostics)
}
