//! Changes the imports of a file: adds a name where its module is imported already, or a new
//! import at its place in the order of the paths.

use std::mem;

use asterion_compile::asterion_syntax::ast::{self, AstNode, SourceFile};
use asterion_compile::asterion_syntax::{self, SyntaxKind};
use asterion_span::{TextRange, TextSize};

use crate::hints::reported::Change;

/// An import of the file, and the names that it will have.
#[derive(Clone)]
struct Written {
    /// Where it is, without a comment above it.
    range: TextRange,
    /// Where it starts with that comment.
    first: TextSize,
    /// Whether it passes on its names (MOD-33). Then it keeps them and its place.
    passes_on: bool,
    path: String,
    /// The import up to its names, with the other name of the module if it has one.
    start: String,
    names: Vec<Name>,
    state: State,
}

#[derive(Clone)]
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
#[derive(Clone)]
pub(crate) struct Imports<'source> {
    source: &'source str,
    written: Vec<Written>,
    /// New imports, each as its whole line.
    new: Vec<String>,
    /// Where the declarations start.
    declarations: TextSize,
}

impl<'source> Imports<'source> {
    pub(crate) fn new(source: &'source str) -> Self {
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
    pub(crate) fn drop(&mut self, range: TextRange) {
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
    pub(crate) fn add(&mut self, path: &str, name: Option<&str>) {
        let mut written = self.written.iter_mut();
        let Some(import) = written.find(|import| !import.passes_on && import.path == path) else {
            let names = name.map_or_else(String::new, |name| format!(" with {name}"));
            self.new.push(format!("import {path}{names}"));
            return;
        };
        if let Some(name) = name
            && !import.names.iter().any(|other| other.text == name)
        {
            let is_sorted = import.names.is_sorted_by_key(|other| other.text.as_str());
            let mut others = import.names.iter();
            let later = others.position(|other| is_sorted && *other.text > *name);
            let new = Name {
                text: name.to_owned(),
                range: None,
            };
            let at = later.unwrap_or(import.names.len());
            import.names.insert(at, new);
        }
        import.state = State::Changed;
    }

    /// What changes in the text.
    pub(crate) fn changes(self) -> Vec<Change> {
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

    /// Puts a new import where the formatter puts it: in the group of the standard library, which is
    /// first, or in that of the others, and there before the first one with a later path.
    fn inserted(&self, new: &str) -> Change {
        let is_standard = is_standard(new);
        let own = self.written.iter().filter(|import| !import.passes_on);
        let group = own.clone();
        let mut group = group.filter(|import| self::is_standard(&import.start) == is_standard);
        let later = group
            .clone()
            .find(|import| words(&import.start).gt(words(new)));
        let (at, text) = if let Some(later) = later {
            (later.range.start(), format!("{new}\n"))
        } else if let Some(last) = group.next_back() {
            (last.range.end(), format!("\n{new}"))
        } else if let (true, Some(first)) = (is_standard, own.clone().next()) {
            (first.range.start(), format!("{new}\n\n"))
        } else if let Some(last) = own.clone().next_back() {
            (last.range.end(), format!("\n\n{new}"))
        } else if let Some(first) = self.written.first() {
            // All of them pass on names, and those come last.
            (first.first, format!("{new}\n\n"))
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

fn is_standard(import: &str) -> bool {
    import.starts_with("import std/")
}

/// The words of the path of an import, by which the formatter sorts.
fn words(import: &str) -> impl Iterator<Item = &str> {
    let path = import.split(' ').nth(1).unwrap_or_default();
    path.split('/')
}

impl Written {
    fn text(&self) -> String {
        let names: Vec<_> = self.names.iter().map(|name| name.text.as_str()).collect();
        if names.is_empty() {
            return self.start.clone();
        }
        let line = format!("{} with {}", self.start, names.join(", "));
        // Many names are written below each other.
        let written = asterion_fmt::format(&line);
        written.map_or(line, |written| written.trim_end().to_owned())
    }
}

fn written(import: &ast::Import) -> Written {
    let visibility = import.visibility();
    let mut start = visibility.as_ref().map_or_else(String::new, |visibility| {
        format!("{} ", visibility.syntax().text())
    });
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
    let range = import.syntax().text_range();
    let mut tokens = asterion_syntax::descendant_tokens(import.syntax());
    let first = tokens.find(|token| !token.kind().is_trivia());
    let first = first.map_or(range.start(), |token| token.text_range().start());
    Written {
        range: TextRange::new(first, range.end()),
        first: range.start(),
        passes_on: visibility.is_some(),
        path,
        start,
        names: names.collect(),
        state: State::Same,
    }
}
