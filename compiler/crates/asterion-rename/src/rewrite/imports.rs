//! The imports that a file needs after its names changed.

use std::collections::{BTreeMap, BTreeSet};

use asterion_span::Span;
use asterion_syntax::ast::{AstNode, Import, ImportList, SourceFile};
use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::declared::{self, Declared, What};
use crate::edits::Changes;
use crate::new_library::{self, Written};
use crate::rewrite::file::File;
use crate::table::Target;

/// What the code of a file needs to import.
#[derive(Debug, Default)]
pub(super) struct Needs {
    /// The names of each new module. A module without names is there for its functions.
    new: BTreeMap<String, BTreeSet<String>>,
    /// The new modules whose word code writes before names.
    written: BTreeSet<String>,
    /// The words of the old modules that code still writes before names.
    kept: BTreeSet<String>,
}

/// An import as it is written.
pub(super) struct Old {
    start: usize,
    end: usize,
    /// Where the last name ends, or the path if there is none.
    last_name: usize,
    pub(super) path: String,
    /// The word that code writes for the module.
    pub(super) word: String,
    /// `pub ` or `pub(pkg) `, or nothing.
    visibility: String,
    pub(super) has_alias: bool,
    names: Vec<SyntaxToken>,
}

/// The names of an import.
#[derive(Debug, Default)]
struct Sorted {
    /// Those that stay.
    left: Vec<String>,
    /// Those that another module has now.
    moved: Vec<Moved>,
}

/// A name that another module has now.
#[derive(Debug)]
struct Moved {
    module: String,
    name: String,
}

/// The import of one module as it will be.
#[derive(Debug, Default)]
struct Line {
    visibility: String,
    /// The word that code writes for the module, if the import gives it one.
    alias: Option<String>,
    names: BTreeSet<String>,
}

impl Line {
    /// The import of `module`.
    fn written(&self, module: &str) -> String {
        let alias = self.alias.iter().map(|alias| format!(" as {alias}"));
        let names: Vec<_> = self.names.iter().map(String::as_str).collect();
        let names = if names.is_empty() {
            String::new()
        } else {
            format!(" ({})", names.join(", "))
        };
        format!(
            "{}import {module}{names}{}",
            self.visibility,
            alias.collect::<String>(),
        )
    }
}

impl Needs {
    pub(super) fn add(&mut self, module: &str, name: Option<&str>) {
        let names = self.new.entry(module.to_owned()).or_default();
        names.extend(name.map(str::to_owned));
        if name.is_none() {
            self.written.insert(module.to_owned());
        }
    }

    /// Notes a name that stays as it is, which begins with `first`.
    pub(super) fn keep(&mut self, first: &Declared) {
        if first.what == What::Module {
            self.kept.insert(first.name.clone());
        }
    }
}

impl File<'_> {
    /// Writes the imports anew that name something with another name now.
    pub(super) fn change_imports(&self, changes: &mut Changes, needs: &Needs) {
        let imports = all(&self.tree);
        let mut lines: BTreeMap<String, Line> = BTreeMap::new();
        for (module, names) in &needs.new {
            let line = lines.entry(module.clone()).or_default();
            line.names.extend(names.iter().cloned());
            let alias = self.aliases.get(module);
            let alias = alias.filter(|_| needs.written.contains(module));
            line.alias = alias.cloned();
        }
        let mut gone: Vec<&Old> = Vec::new();
        let of_library = imports
            .iter()
            .filter(|import| import.path.starts_with("std/"));
        for import in of_library {
            let sorted = self.sorted(import, needs, changes);
            let is_used = needs.kept.contains(&import.word);
            // Some names of a module that is still there can be somewhere else now.
            let has_new = !self.renaming.new.has(&import.path)
                && self.renaming.table.most_of(&import.path).is_some();
            let is_moved_whole = import.names.is_empty() && !is_used && has_new;
            let has_all = sorted.moved.is_empty() && sorted.left.len() == import.names.len();
            if has_all && !is_moved_whole {
                continue;
            }
            self.replace(import, sorted, needs, &mut lines);
            gone.push(import);
        }
        self.write(changes, &imports, &gone, lines);
    }

    /// Adds what an import becomes.
    fn replace(
        &self,
        import: &Old,
        sorted: Sorted,
        needs: &Needs,
        lines: &mut BTreeMap<String, Line>,
    ) {
        let Sorted { left, moved } = sorted;
        for Moved { module, name } in moved {
            let line = lines.entry(module).or_default();
            line.visibility.clone_from(&import.visibility);
            line.names.insert(name);
        }
        if needs.kept.contains(&import.word) || !left.is_empty() {
            let line = lines.entry(import.path.clone()).or_default();
            line.visibility.clone_from(&import.visibility);
            line.alias = import.has_alias.then(|| import.word.clone());
            line.names.extend(left);
        } else if import.names.is_empty()
            && needs.new.is_empty()
            && let Some(new) = self.renaming.table.most_of(&import.path)
        {
            // Nothing of it is used, and it stays so.
            lines.entry(new.to_owned()).or_default();
        }
    }

    /// The names of an import that stay, and those that are in another module now, unless they are
    /// written with their type and need no import.
    fn sorted(&self, import: &Old, needs: &Needs, changes: &mut Changes) -> Sorted {
        let mut sorted = Sorted::default();
        for name in &import.names {
            let place = self.places.get(&name.text_range().start());
            let declared = place.and_then(|place| self.declared(*place));
            let line = declared.as_ref().and_then(|declared| self.line(declared));
            let Some(line) = line else {
                sorted.left.push(name.text().to_owned());
                continue;
            };
            let Some(target) = &line.target else {
                if let Some(why) = &line.by_hand {
                    let text = format!("{}.{}: {why}", import.path, name.text());
                    changes.note(import.start, text);
                }
                continue;
            };
            let Target {
                module,
                name: is_called,
                ..
            } = target;
            if new_library::is_everywhere(module) {
                continue;
            }
            // A function that is written with its type now needs no import.
            let is_needed = needs.new.get(module);
            let has_import = name.kind() == SyntaxKind::UpperIdent
                || !import.visibility.is_empty()
                || is_needed.is_some_and(|names| names.contains(is_called))
                || self.renaming.new.written(module, is_called) == Written::WithModule;
            if has_import {
                sorted.moved.push(Moved {
                    module: module.clone(),
                    name: is_called.clone(),
                });
            }
        }
        sorted
    }

    /// Takes out the old imports, and writes the new ones where the first of them was.
    fn write(
        &self,
        changes: &mut Changes,
        imports: &[Old],
        gone: &[&Old],
        mut lines: BTreeMap<String, Line>,
    ) {
        // What another import has needs none.
        let kept = imports.iter().filter(|import| {
            let mut gone = gone.iter();
            !gone.any(|other| other.start == import.start)
        });
        for import in kept {
            let has = |name: &String| import.names.iter().any(|own| own.text() == name);
            let Some(line) = lines.get_mut(&import.path) else {
                continue;
            };
            line.names.retain(|name| !has(name));
            if line.names.is_empty() {
                lines.remove(&import.path);
            } else {
                let more: Vec<_> = line.names.iter().cloned().collect();
                let more = more.join(", ");
                let more = if import.names.is_empty() {
                    format!(" ({more})")
                } else {
                    format!(", {more}")
                };
                changes.edit(import.last_name, import.last_name, more);
                lines.remove(&import.path);
            }
        }
        self.note_names_that_are_there(changes, &lines);
        let texts = lines.iter().map(|(module, line)| line.written(module));
        let text = texts.collect::<Vec<_>>().join("\n");
        let Some((first, others)) = gone.split_first() else {
            if !text.is_empty() {
                let at = imports
                    .first()
                    .map_or_else(|| self.start(), |import| import.start);
                let space = if imports.is_empty() { "\n\n" } else { "\n" };
                changes.edit(at, at, format!("{text}{space}"));
            }
            return;
        };
        let line_end = |end: usize| {
            let rest = self.text().get(end..).unwrap_or_default();
            end + usize::from(rest.starts_with('\n'))
        };
        if text.is_empty() {
            changes.edit(first.start, line_end(first.end), "");
        } else {
            changes.edit(first.start, first.end, text);
        }
        for import in others {
            changes.edit(import.start, line_end(import.end), "");
        }
    }

    /// Notes each new import whose module or name is that of a declaration of the file.
    fn note_names_that_are_there(&self, changes: &mut Changes, lines: &BTreeMap<String, Line>) {
        let file = SourceFile::cast(self.tree.clone());
        let items = file.iter().flat_map(SourceFile::items);
        let names = items.filter_map(|item| declared::name_of(&item));
        for name in names {
            let start = name.text_range().start();
            let place = Span {
                file: self.id,
                range: name.text_range(),
            };
            let line = self.declared(place).and_then(|own| self.line(&own));
            let target = line.and_then(|line| line.target);
            let name = target.map_or_else(|| name.text().to_owned(), |target| target.name);
            let is_import = |(module, line): (&String, &Line)| {
                module.rsplit('/').next() == Some(&name) || line.names.contains(&name)
            };
            if lines.iter().any(is_import) {
                changes.note(
                    start.into(),
                    format!("an import has the name `{name}` as well"),
                );
            }
        }
    }

    /// Where the first import goes: before the first declaration, after what the file says about
    /// itself.
    fn start(&self) -> usize {
        let file = SourceFile::cast(self.tree.clone());
        let mut items = file.iter().flat_map(SourceFile::items);
        items
            .next()
            .map_or(0, |item| item.syntax().text_range().start().into())
    }
}

/// The imports of a file.
pub(super) fn all(tree: &SyntaxNode) -> Vec<Old> {
    let file = SourceFile::cast(tree.clone());
    let imports = file.iter().flat_map(SourceFile::imports);
    imports.filter_map(|import| written(&import)).collect()
}

fn written(import: &Import) -> Option<Old> {
    let tokens: Vec<_> = asterion_syntax::child_tokens(import.syntax())
        .filter(|token| !token.kind().is_trivia())
        .collect();
    let keyword = tokens
        .iter()
        .find(|token| token.kind() == SyntaxKind::ImportKw)?;
    let visibility = import.visibility();
    let start = visibility
        .as_ref()
        .map_or(keyword.text_range().start(), |visibility| {
            visibility.syntax().text_range().start()
        });
    let last = asterion_syntax::descendant_tokens(import.syntax())
        .filter(|token| !token.kind().is_trivia())
        .last()?;
    // The path goes on after each `/`. What comes after `as` is another name.
    let mut path = Vec::new();
    let mut last_name = last.text_range().end();
    let mut alias = None;
    let mut is_path = true;
    for word in import.path() {
        let before = declared::before(&word);
        let is_after = |kind| before.as_ref().is_some_and(|before| before.kind() == kind);
        if is_path && (is_after(SyntaxKind::ImportKw) || is_after(SyntaxKind::Slash)) {
            path.push(word.text().to_owned());
            last_name = word.text_range().end();
        } else {
            // The word `as` itself is a name as well.
            is_path = false;
            alias = Some(word.text().to_owned());
        }
    }
    let names = import.names();
    let names = names.iter().flat_map(ImportList::names);
    let names: Vec<_> = names
        .filter_map(|name| name.lower().or_else(|| name.upper()))
        .collect();
    if let Some(last) = names.last() {
        last_name = last.text_range().end();
    }
    Some(Old {
        start: start.into(),
        end: last.text_range().end().into(),
        last_name: last_name.into(),
        word: alias.clone().or_else(|| path.last().cloned())?,
        has_alias: alias.is_some(),
        path: path.join("/"),
        visibility: visibility
            .map(|visibility| format!("{} ", visibility.syntax().text()))
            .unwrap_or_default(),
        names,
    })
}
