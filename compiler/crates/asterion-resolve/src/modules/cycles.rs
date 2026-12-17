//! Which modules import each other (MOD-04, MOD-05), and which ones the prelude needs.

use asterion_diag::{Diagnostics, Location, Report};
use asterion_span::{FileId, UnorderedMap};
use asterion_spec::SpecRule;

use crate::modules::names::Program;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Progress {
    /// Its imports are being followed right now.
    Started,
    Finished,
}

/// A module on the way from where the search started.
struct Step<'program> {
    file: FileId,
    path: &'program str,
    /// How many of its imports were followed.
    followed: usize,
}

/// The prelude and all modules that it imports, directly or through others. They cannot use the
/// prelude themselves, because it needs them first.
#[must_use]
pub fn needed_by_prelude(program: &Program<'_>, prelude: FileId) -> Vec<FileId> {
    let mut found = vec![prelude];
    let mut followed = 0;
    while let Some(file) = found.get(followed).copied() {
        followed += 1;
        for import in &(program.trees)(file).imports {
            let target = program.modules.find(&import.path);
            found.extend(target.filter(|target| !found.contains(target)));
        }
    }
    found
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
            let Some(target) = program.modules.find(&import.path) else {
                continue;
            };
            match progress.get(&target) {
                None => {
                    progress.insert(target, Progress::Started);
                    way.push(Step {
                        file: target,
                        path: &import.path,
                        followed: 0,
                    });
                }
                Some(Progress::Started) => {
                    let place = Location::node(tree.imports_id, import.node);
                    diagnostics.error(cycle(&way, target, place));
                }
                Some(Progress::Finished) => {}
            }
        }
    }
    diagnostics
}

fn cycle(way: &[Step<'_>], target: FileId, place: Location) -> Report {
    let cycle = way.iter().skip_while(|step| step.file != target);
    let mut paths: Vec<_> = cycle.map(|step| step.path).collect();
    if let [only] = paths[..] {
        let message = format!("the module `{only}` imports itself");
        return Report::new(SpecRule::MOD_05, place, message);
    }
    paths.extend(paths.first().copied());
    Report::new(
        SpecRule::MOD_05,
        place,
        format!("these modules import each other: {}", paths.join(" -> ")),
    )
    .note("move what both sides need into a module of its own, or join the modules")
}
