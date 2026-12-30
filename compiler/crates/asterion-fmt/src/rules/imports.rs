//! The order of imports, and the names that they bring.

use asterion_syntax::{SyntaxKind, SyntaxNode};

use super::effects;
use crate::comments::{self, Content, Entry};
use crate::doc::Doc;
use crate::lists::{self, COMMAS};

/// Sorts the imports of a file by their paths, those of the standard library in a group before the
/// others. Blank lines between the others are kept, so that packages and the modules of the program
/// can be groups of their own. Imports with a comment between them stay as they are, because it
/// may be about several of them. Those that pass on names come last and keep their order, which is
/// that of the documentation (MOD-33).
pub(super) fn arranged(mut entries: Vec<Entry>) -> Vec<Entry> {
    let Some(start) = entries.iter().position(is_import) else {
        return entries;
    };
    let count = entries
        .iter()
        .skip(start)
        .take_while(|entry| is_import(entry));
    let mut after = entries.split_off(start + count.count());
    let mut imports = entries.split_off(start);
    let follows_comment = !entries.is_empty() && !starts_group(&imports);
    if follows_comment || after.iter().any(is_import) {
        entries.append(&mut imports);
        entries.append(&mut after);
        return entries;
    }
    let (passed_on, imports): (Vec<_>, Vec<_>) = imports.into_iter().partition(passes_on);
    let (standard, others): (Vec<_>, Vec<_>) = imports.into_iter().partition(is_standard);
    let mut groups = vec![standard];
    for import in others {
        match groups.last_mut() {
            Some(group) if groups_with(group, &import) => group.push(import),
            _ => groups.push(vec![import]),
        }
    }
    for mut group in groups {
        group.sort_by_cached_key(path);
        for (index, mut import) in group.into_iter().enumerate() {
            import.blank_before = index == 0 && !entries.is_empty();
            entries.push(import);
        }
    }
    for (index, mut import) in passed_on.into_iter().enumerate() {
        // The comment above it is the heading of a group.
        import.blank_before |= index == 0 || has_heading(&import);
        import.blank_before &= !entries.is_empty();
        entries.push(import);
    }
    entries.append(&mut after);
    entries
}

fn passes_on(import: &Entry) -> bool {
    matches!(&import.content, Content::Element(node) if keeps_order(node))
}

/// Whether an import passes on names, whose order has a meaning.
pub(crate) fn keeps_order(import: &SyntaxNode) -> bool {
    let mut parts = import.children();
    parts.any(|part| part.kind() == SyntaxKind::Visibility)
}

fn has_heading(import: &Entry) -> bool {
    let tokens = match &import.content {
        Content::Element(node) => Some(asterion_syntax::child_tokens(node)),
        Content::Comment(_) => None,
    };
    let mut tokens = tokens.into_iter().flatten();
    tokens.any(|token| token.kind() == SyntaxKind::DocComment)
}

fn starts_group(imports: &[Entry]) -> bool {
    imports.first().is_some_and(|import| import.blank_before)
}

/// Whether `import`, which is not of the standard library, goes on with `group`.
fn groups_with(group: &[Entry], import: &Entry) -> bool {
    !import.blank_before && !group.is_empty() && !group.iter().any(is_standard)
}

fn is_import(entry: &Entry) -> bool {
    matches!(&entry.content, Content::Element(node) if node.kind() == SyntaxKind::Import)
}

fn is_standard(import: &Entry) -> bool {
    path(import).first().is_some_and(|word| word == "std")
}

/// The words of the path, with those of another name after it.
fn path(import: &Entry) -> Vec<String> {
    let words = match &import.content {
        Content::Element(node) => Some(asterion_syntax::child_tokens(node)),
        Content::Comment(_) => None,
    };
    let words = words.into_iter().flatten();
    words
        .filter(|word| word.kind() == SyntaxKind::LowerIdent)
        .map(|word| word.text().to_owned())
        .collect()
}

/// Puts the names of an import in alphabetical order. Names that it passes on keep theirs, and so do
/// names with comments between them, which may be about several of them.
pub(crate) fn sort_names(list: &SyntaxNode, names: &mut [Entry]) {
    let is_kept = list.parent().as_ref().is_some_and(keeps_order);
    if is_kept || comments::direct_comments(list).next().is_some() {
        return;
    }
    names.sort_by_cached_key(|name| match &name.content {
        Content::Element(node) => node.text().to_string(),
        Content::Comment(_) => String::new(),
    });
    // A blank line between two names was not between these two.
    for name in names {
        name.blank_before = false;
    }
}

/// The names after `with` in an import, in alphabetical order unless it passes them on. If they do
/// not fit on the line, they fill the lines after it. Names with comments between them keep their order, each on its line.
pub(crate) fn imported_names(node: &SyntaxNode) -> Doc {
    if comments::direct_comments(node).next().is_some() {
        let entries = comments::entries(node.children_with_tokens());
        let names = lists::elements(entries, COMMAS.without_last(), &super::node);
        let names = names.unwrap_or_else(Doc::nothing);
        return Doc::from([Doc::Line, names]).indent();
    }
    let mut names: Vec<_> = node.children().collect();
    if !node.parent().as_ref().is_some_and(keeps_order) {
        names.sort_by_cached_key(|name| name.text().to_string());
    }
    Doc::from([Doc::Line, effects::fill(names.into_iter())]).indent()
}
