//! Changes the imports of a file: adds a name where its module is imported already, or a new
//! import at its place in the order of the paths.

use std::mem;

use asterion_compile::asterion_syntax::ast::{self, AstNode, SourceFile};
use asterion_compile::asterion_syntax::{self, SyntaxKind};
use asterion_span::{TextRange, TextSize};

use crate::hints::reported::Change;

/// An import of the file, and the names that it will have.
struct Written {
    range: TextRange,
    path: String,
    /// The import up to its names, with the other name of the module if it has one.
    start: String,
    names: Vec<Name>,
    state: State,
}

struct Name {
    text: String,
    /// Where it is, unless it is new.
    range: Option<TextRange>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Same,
    Changed,
    Dropped,
}

/// The imports of a file, and the changes that were asked for.
pub(super) struct Imports<'source> {
    source: &'source str,
    written: Vec<Written>,
    /// New imports, each as its whole line.
    new: Vec<String>,
    /// Where the declarations start.
    declarations: TextSize,
}

impl<'source> Imports<'source> {
    pub(super) fn new(source: &'source str) -> Self {
        let mut imports = Self {
            source,
            written: Vec::new(),
            new: Vec::new(),
            declarations: TextSize::default(),
        };
        if let Some(file) = SourceFile::cast(asterion_syntax::parse(source).syntax()) {
            let first = file.items().next();
            let first = first.map(|item| item.syntax().text_range().start());
            imports.declarations = first.unwrap_or_else(|| file.syntax().text_range().end());
            imports.written = file.imports().map(|import| written(&import)).collect();
        }
        imports
    }

    /// Takes the name at `range` out of its import, or the whole import that is there.
    pub(super) fn drop(&mut self, range: TextRange) {
        for import in &mut self.written {
            if import.range == range {
                import.state = State::Dropped;
            } else if import.range.contains_range(range) {
                import.names.retain(|name| name.range != Some(range));
                import.state = if import.names.is_empty() {
                    State::Dropped
                } else {
                    State::Changed
                };
            }
        }
    }

    /// Imports the module `path`, and `name` of it if there is one.
    pub(super) fn add(&mut self, path: &str, name: Option<&str>) {
        let mut written = self.written.iter_mut();
        let Some(import) = written.find(|import| import.path == path) else {
            let names = name.map_or_else(String::new, |name| format!(" with {name}"));
            self.new.push(format!("import {path}{names}"));
            return;
        };
        if let Some(name) = name
            && !import.names.iter().any(|other| other.text == name)
        {
            import.names.push(Name {
                text: name.to_owned(),
                range: None,
            });
        }
        import.state = State::Changed;
    }

    /// What changes in the text.
    pub(super) fn changes(self) -> Vec<Change> {
        let mut changes = Vec::new();
        let mut new = self.new.join("\n");
        for import in &self.written {
            match import.state {
                State::Same => {}
                State::Changed => changes.push(Change {
                    range: import.range,
                    text: import.text(),
                }),
                // A new import takes the place of the one that goes away.
                State::Dropped if !new.is_empty() => changes.push(Change {
                    range: import.range,
                    text: mem::take(&mut new),
                }),
                State::Dropped => changes.push(Change {
                    range: self.line(import.range),
                    text: String::new(),
                }),
            }
        }
        if !new.is_empty() {
            changes.push(self.inserted(&new));
        }
        changes
    }

    /// Puts a new import before the first one that the formatter puts after it, or after all of them.
    fn inserted(&self, new: &str) -> Change {
        let mut written = self.written.iter();
        let later = written.find(|import| place(&import.start) > place(new));
        let (at, text) = if let Some(later) = later {
            (later.range.start(), format!("{new}\n"))
        } else if let Some(last) = self.written.last() {
            (last.range.end(), format!("\n{new}"))
        } else {
            (self.declarations, format!("{new}\n\n"))
        };
        Change {
            range: TextRange::empty(at),
            text,
        }
    }

    /// The range together with the end of its line.
    fn line(&self, range: TextRange) -> TextRange {
        let after = self.source.get(usize::from(range.end())..);
        let has_end = after.is_some_and(|after| after.starts_with('\n'));
        let end = range.end() + TextSize::from(u32::from(has_end));
        TextRange::new(range.start(), end)
    }
}

/// What the order of an import depends on: those of the standard library are first, and then the
/// path counts.
fn place(import: &str) -> (bool, &str) {
    (!import.starts_with("import std/"), import)
}

impl Written {
    fn text(&self) -> String {
        let names: Vec<_> = self.names.iter().map(|name| name.text.as_str()).collect();
        if names.is_empty() {
            return self.start.clone();
        }
        format!("{} with {}", self.start, names.join(", "))
    }
}

fn written(import: &ast::Import) -> Written {
    let mut start = String::new();
    let mut path = String::new();
    let mut is_path = true;
    for token in asterion_syntax::child_tokens(import.syntax()) {
        let kind = token.kind();
        if kind == SyntaxKind::WithKw {
            break;
        }
        if kind.is_trivia() {
            continue;
        }
        let is_name = kind == SyntaxKind::LowerIdent;
        let follows_name = !start.ends_with([' ', '/']);
        if is_name && follows_name && !start.is_empty() {
            // `as`, and the name after it.
            is_path = false;
            start.push(' ');
        }
        start.push_str(token.text());
        if kind == SyntaxKind::ImportKw {
            start.push(' ');
        } else if is_path {
            path.push_str(token.text());
        }
    }
    let names = import.names().into_iter().flat_map(|list| list.names());
    let names = names.filter_map(|name| name.upper().or(name.lower()));
    let names = names.map(|name| Name {
        range: Some(name.text_range()),
        text: name.text().to_owned(),
    });
    Written {
        range: import.syntax().text_range(),
        path,
        start,
        names: names.collect(),
        state: State::Same,
    }
}
