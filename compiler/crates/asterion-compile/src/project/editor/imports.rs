//! The entries for the imports of a file.

use asterion_resolve::TraitNames;
use asterion_span::{FileId, Span, TextRange, TextSize};

use crate::files::File;
use crate::project::Project;
use crate::project::editor::tokens;
use crate::project::index::{self, Spot};
use crate::project::places::{self, Referred};

/// The imported modules of a file, and the names that it imports from them.
pub(crate) fn of(
    project: &Project<'_>,
    modules: &asterion_resolve::Modules,
    file: &File,
) -> Vec<Spot> {
    let mut entries = Vec::new();
    for import in file.syntax().imports() {
        let path = tokens::path_of(&import);
        let (Some(first), Some(last)) = (path.first(), path.last()) else {
            continue;
        };
        let range = TextRange::new(first.text_range().start(), last.text_range().end());
        let path: Vec<_> = path.iter().map(|token| token.text().to_owned()).collect();
        let path = path.join("/");
        let Some(target) = modules.find_from(file.id, &path) else {
            continue;
        };
        let target = project.file(target);
        let referred = Referred {
            place: Some(Span {
                file: target.id,
                range: TextRange::empty(TextSize::default()),
            }),
            header: format!("import {path}"),
            doc: String::new(),
        };
        entries.push(index::spot(range, None, None, Some(referred)));
        let names = import.names().into_iter().flat_map(|list| list.names());
        for name in names {
            let Some(token) = name.upper().or_else(|| name.lower()) else {
                continue;
            };
            let referred = declared_in(project, modules, target.id, token.text());
            entries.push(index::spot(token.text_range(), None, None, referred));
        }
    }
    entries
}

/// The declaration called `name` of a module, or the one that it passes on.
fn declared_in(
    project: &Project<'_>,
    modules: &asterion_resolve::Modules,
    module: FileId,
    name: &str,
) -> Option<Referred> {
    let (tree, none) = (|file| project.tree(file), TraitNames::default());
    let program = project.names(modules, &tree, &|_, _| true, &none);
    let given = program.given(module, project.symbols.find(name)?)?;
    let item = given.item.id;
    places::referred(project.file(item.file), item, None)
}
