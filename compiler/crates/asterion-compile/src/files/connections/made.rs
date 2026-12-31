//! Which files a package needs beside its effects, and which of those that it has are old.

use asterion_diag::{Diagnostics, Report};
use asterion_span::{FileId, Span, TextRange, UnorderedSet};
use asterion_syntax::ast::SourceFile;

use crate::files::connections::declared::Declared;
use crate::files::connections::problem::Problem;
use crate::files::connections::{old, written};
use crate::files::{File, Origin};
use crate::project::Project;

/// How every file begins that `asterion api write` makes.
pub const MADE: &str = "/// Made by `asterion api write` from `";

/// What a name has at its end that such a file belongs to.
pub(crate) const ENDING: &str = "_remote";

/// A file that connects the two sides of an API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    /// The path of its module, such as `stock_remote`.
    pub module: String,
    /// Its text, which `asterion fmt` still has to lay out.
    pub text: String,
}

/// The connection for the effect in a file, if there is an `api` in it.
pub(super) fn made(module: &str, syntax: &SourceFile) -> Option<Result<Connection, Vec<Problem>>> {
    let declared = Declared::read(module, syntax)?;
    Some(declared.map(|declared| Connection {
        module: format!("{module}{ENDING}"),
        text: written::file(module, &declared),
    }))
}

/// What there is to write for a package, and what is wrong with it.
#[derive(Default)]
pub(crate) struct Connections {
    pub(crate) made: Vec<Connection>,
    pub(crate) problems: Vec<Report>,
}

/// The connections of a package.
pub(crate) fn of_files(files: &[File]) -> Connections {
    let mut found = Connections::default();
    let files = files.iter().filter(|file| is_source(file));
    for file in files {
        match made(&file.module, file.syntax()) {
            Some(Ok(connection)) => found.made.push(connection),
            Some(Err(problems)) => {
                let problems = problems.into_iter();
                let problems = problems.map(|problem| problem.report(span(file.id, problem.range)));
                found.problems.extend(problems);
            }
            None => {}
        }
    }
    found
}

/// The files that are not what `asterion api write` would make now, with an error for each.
pub(crate) fn old_files(project: &Project<'_>, found: &mut Diagnostics) -> UnorderedSet<FileId> {
    let mut files = UnorderedSet::default();
    let here = project.packages.iter().filter(|link| !link.is_fetched);
    for link in here {
        let own = project.others.iter();
        let own = own.filter(|file| file.package == link.package && is_source(file));
        let own: Vec<_> = own.collect();
        for file in &own {
            let Some(source) = file.module.strip_suffix(ENDING) else {
                continue;
            };
            if !old::is_made(file.syntax()) {
                continue;
            }
            let from = own.iter().find(|other| other.module == source);
            if let Some(report) = old::report(file, from.copied()) {
                found.error(report);
                files.insert(file.id);
            }
        }
    }
    files
}

fn is_source(file: &File) -> bool {
    file.origin == Origin::Source && !file.is_test()
}

pub(crate) fn span(file: FileId, range: TextRange) -> Span {
    Span { file, range }
}
