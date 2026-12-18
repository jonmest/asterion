//! Names of modules that an import could not tell from something else.

use asterion_diag::{Diagnostics, Location, Report};
use asterion_span::{Span, TextRange};
use asterion_spec::SpecRule;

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
