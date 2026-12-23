//! Which modules import each other (MOD-04, MOD-05).

use asterion_diag::{Diagnostics, Location, Report};
use asterion_span::{FileId, UnorderedMap};
use asterion_spec::SpecRule;

use crate::modules::checks::indexes;
use crate::modules::item_tree::Import;
use crate::modules::names::Program;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Progress {
    /// Its imports are being followed right now.
    Started,
    Finished,
}

/// A module on the way from where the search started.
struct Step {
    file: FileId,
    path: String,
    /// How many of its imports were followed.
    followed: usize,
}

/// Reports every import that leads back to a module that is on the way to it. The search uses a
/// list instead of recursion, so a long chain of imports is no problem (ARC-20).
#[must_use]
pub fn import_cycles(program: &Program<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    let mut progress = UnorderedMap::default();
    for (path, file) in program.modules.iter() {
        if progress.get(&file).is_some() {
            continue;
        }
        progress.insert(file, Progress::Started);
        let mut way = vec![Step {
            file,
            path,
            followed: 0,
        }];
        while let Some(step) = way.last_mut() {
            let tree = (program.trees)(step.file);
            let Some(import) = tree.imports.get(step.followed) else {
                progress.insert(step.file, Progress::Finished);
                way.pop();
                continue;
            };
            step.followed += 1;
            let Some(target) = program.modules.find_from(step.file, &import.path) else {
                continue;
            };
            match progress.get(&target) {
                None => {
                    progress.insert(target, Progress::Started);
                    way.push(Step {
                        file: target,
                        path: import.path.clone(),
                        followed: 0,
                    });
                }
                Some(Progress::Started) => {
                    let place = Location::node(tree.imports_id, import.node);
                    let start = way.iter().position(|step| step.file == target);
                    let circle = way.get(start.unwrap_or(0)..).unwrap_or_default();
                    let report =
                        with_index(program, circle).unwrap_or_else(|| cycle(circle, place));
                    diagnostics.error(report);
                }
                Some(Progress::Finished) => {}
            }
        }
    }
    diagnostics
}

/// The modules of a circle as a message shows them, which end with the first one.
fn shown(circle: &[Step]) -> String {
    let mut paths: Vec<_> = circle.iter().map(|step| &*step.path).collect();
    paths.extend(paths.first().copied());
    paths.join(" -> ")
}

fn cycle(circle: &[Step], place: Location) -> Report {
    if let [only] = circle {
        let message = format!("the module `{}` imports itself", only.path);
        return Report::new(SpecRule::MOD_05, place, message);
    }
    let message = format!("these modules import each other: {}", shown(circle));
    Report::new(SpecRule::MOD_05, place, message)
        .note("move what both sides need into a module of its own, or join the modules")
}

/// The report about a circle in which a module imports an index that passes on what is in a module
/// of the circle. It is about that import, because the index needs its own ones.
fn with_index(program: &Program<'_>, circle: &[Step]) -> Option<Report> {
    let importing = |step: &Step| -> Option<&Import> {
        let imports = &(program.trees)(step.file).imports;
        imports.get(step.followed.checked_sub(1)?)
    };
    let next = circle.iter().cycle().skip(1);
    let mut steps = circle.iter().zip(next);
    let (part, index) = steps.find(|(part, index)| {
        part.file != index.file && importing(index).is_some_and(Import::passes_on)
    })?;
    let import = importing(part)?;
    let place = Location::node((program.trees)(part.file).imports_id, import.node);
    let message = format!(
        "`{}` is the index of `{}`, so this import is a circle: {}",
        index.path,
        part.path,
        shown(circle)
    );
    let report = Report::new(SpecRule::MOD_05, place, message);
    let lines = indexes::imports_of_parts(program, index.file, import);
    Some(if lines.is_empty() {
        report.note(format!(
            "the parts of a folder import each other, and not their index: import what this module \
             needs from the one that declares it, and move what `{}` declares itself into a part",
            index.path
        ))
    } else {
        report.note(format!(
            "the parts of a folder import each other: write {}",
            lines.join(" and ")
        ))
    })
}
