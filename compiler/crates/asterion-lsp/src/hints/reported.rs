//! Quick fixes for errors and warnings whose message says what to change (PKG-24).

use asterion_compile::Compilation;
use asterion_compile::asterion_syntax::{self, SyntaxNode};
use asterion_diag::{Diagnostic, Edit, Hint, Report};
use asterion_span::{FileId, TextRange, TextSize};
use serde_json::{Map, Value, json};

use crate::diagnostics;
use crate::hints::fix::{self, Place};
use crate::hints::imports::Imports;
use crate::hints::layout::Layout;
use crate::reply;
use crate::text;

/// A part of the text, and what takes its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) range: TextRange,
    pub(crate) text: String,
}

/// The changes of one file.
struct Changed {
    file: FileId,
    changes: Vec<Change>,
}

/// A change that a message offers.
struct Offer<'report> {
    title: String,
    edits: &'report [Edit],
    /// What it is called for all messages of its kind, if it can be done for all.
    all: Option<&'report str>,
}

/// The quick fixes for the errors and warnings of `file` that `place` touches. Where a fix can be
/// done for all messages of its kind in the file, there is an entry for that as well.
pub(crate) fn actions(compilation: &Compilation, file: FileId, place: &Place<'_>) -> Vec<Value> {
    let mut found = Vec::new();
    let mut titles: Vec<String> = Vec::new();
    let mut kinds: Vec<&str> = Vec::new();
    for report in reports(compilation, file) {
        let span = diagnostics::place(compilation, report.location());
        if !span.is_some_and(|span| fix::touches(span.range, place.range)) {
            continue;
        }
        let offers = offers(report);
        let rank = match offers.len() {
            1 => Rank::Only,
            _ => Rank::OneOfSeveral,
        };
        for offer in offers {
            if !titles.contains(&offer.title)
                && let Some(changes) = changes(compilation, offer.edits.iter())
            {
                found.push(action(compilation, &offer.title, rank, &changes, place));
                titles.push(offer.title);
                kinds.extend(offer.all.filter(|all| !kinds.contains(all)));
            }
        }
    }
    for kind in kinds {
        let offers = reports(compilation, file).flat_map(offers);
        let edits: Vec<_> = offers
            .filter(|offer| offer.all == Some(kind))
            .map(|offer| offer.edits)
            .collect();
        if edits.len() > 1
            && let Some(changes) = changes(compilation, edits.into_iter().flatten())
        {
            found.push({
                let title = capitalized(kind);
                action(compilation, &title, Rank::OneOfSeveral, &changes, place)
            });
        }
    }
    found
}

/// The errors and warnings of a file.
fn reports(compilation: &Compilation, file: FileId) -> impl Iterator<Item = &Report> {
    let reports = compilation.diagnostics.iter().map(Diagnostic::report);
    reports.filter(move |report| {
        let span = diagnostics::place(compilation, report.location());
        span.is_some_and(|span| span.file == file)
    })
}

/// What a message offers: the hints that say what to change, and the fixes.
fn offers(report: &Report) -> Vec<Offer<'_>> {
    let hints = report.hints().iter().filter(|hint| !hint.edits.is_empty());
    let hints = hints.map(|hint| Offer {
        title: title(hint),
        edits: &hint.edits,
        all: None,
    });
    let fixes = report.fixes().iter().map(|fix| Offer {
        title: capitalized(&fix.title),
        edits: &fix.edits,
        all: fix.all.as_deref(),
    });
    hints.chain(fixes).collect()
}

/// A short title for a hint, whose message is a sentence for the terminal.
fn title(hint: &Hint) -> String {
    let mut imports = hint.edits.iter().filter_map(|edit| {
        let Edit::Import { path, name, .. } = edit else {
            return None;
        };
        Some((path, name))
    });
    match imports.next_back() {
        Some((path, Some(name))) => format!("Import `{name}` from `{path}`"),
        Some((path, None)) => format!("Import `{path}`"),
        None => capitalized(&hint.message),
    }
}

fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

/// The changes of each file that `edits` stand for. `None` if there are none, or if one is about
/// something that the text of its file does not have, or about the standard library.
fn changes<'report>(
    compilation: &Compilation,
    edits: impl Iterator<Item = &'report Edit>,
) -> Option<Vec<Changed>> {
    let mut files: Vec<(FileId, Vec<&Edit>)> = Vec::new();
    for edit in edits {
        let file = if let Edit::Import { file, .. } = edit {
            *file
        } else {
            diagnostics::place(compilation, edit.location()?)?.file
        };

        if compilation.is_library(file) {
            return None;
        }
        match files.iter_mut().find(|(known, _)| *known == file) {
            Some((_, edits)) => edits.push(edit),
            None => files.push((file, vec![edit])),
        }
    }
    let changed = files.into_iter().map(|(file, edits)| {
        let changes = changes_in(compilation, file, &edits)?;
        Some(Changed { file, changes })
    });
    let changed: Vec<_> = changed.collect::<Option<_>>()?;
    (!changed.is_empty()).then_some(changed)
}

/// The changes of the text of one file.
fn changes_in(compilation: &Compilation, file: FileId, edits: &[&Edit]) -> Option<Vec<Change>> {
    let source = compilation.files[file].text();
    let root: SyntaxNode = asterion_syntax::parse(source).syntax();
    let layout = Layout {
        source,
        root: &root,
    };
    let mut imports = Imports::new(source);
    let mut changes = Vec::new();
    for edit in edits {
        if let Edit::Import { path, name, .. } = edit {
            imports.add(path, name.as_deref());
            continue;
        }
        let range = diagnostics::place(compilation, edit.location()?)?.range;
        if let Edit::DropImported(_) = edit {
            imports.drop(range);
        } else {
            changes.extend(layout.changes(edit, range)?);
        }
    }
    changes.extend(imports.changes());
    changes.sort_by_key(|change| (change.range.start(), change.range.end()));
    changes.dedup();
    (!changes.is_empty()).then(|| formatted(source, changes))
}

/// The same changes, or one that also puts the code around them in the form of `asterion fmt`, if
/// the file has that form now.
fn formatted(source: &str, changes: Vec<Change>) -> Vec<Change> {
    if !asterion_fmt::format(source).is_ok_and(|formatted| formatted == source) {
        return changes;
    }
    let mut new_text = source.to_owned();
    for change in changes.iter().rev() {
        let range = usize::from(change.range.start())..usize::from(change.range.end());
        if new_text.get(range.clone()).is_some() {
            new_text.replace_range(range, &change.text);
        }
    }
    let Ok(wanted) = asterion_fmt::format(&new_text) else {
        return changes;
    };
    if wanted == new_text {
        return changes;
    }
    vec![difference(source, &wanted)]
}

/// The lines that are different in two texts, as one change.
fn difference(before: &str, after: &str) -> Change {
    let lines =
        |text: &str| -> Vec<String> { text.split_inclusive('\n').map(str::to_owned).collect() };
    let (old, new) = (lines(before), lines(after));
    let same = old.iter().zip(&new).take_while(|(old, new)| old == new);
    let same_start = same.count();
    let most = old.len().min(new.len()) - same_start;
    let ends = old.iter().rev().zip(new.iter().rev()).take(most);
    let same_end = ends.take_while(|(old, new)| old == new).count();
    let length = |lines: &[String]| -> usize { lines.iter().map(String::len).sum() };
    let part = |lines: &[String]| -> String {
        let middle = lines.iter().take(lines.len() - same_end).skip(same_start);
        middle.map(String::as_str).collect()
    };
    let start = length(old.get(..same_start).unwrap_or_default());
    let end = before.len() - length(old.get(old.len() - same_end..).unwrap_or_default());
    let offset = |at: usize| TextSize::try_from(at).unwrap_or_default();
    Change {
        range: TextRange::new(offset(start), offset(end)),
        text: part(&new),
    }
}

/// Whether a change is the only one that a message offers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rank {
    Only,
    OneOfSeveral,
}

fn action(
    compilation: &Compilation,
    title: &str,
    rank: Rank,
    changed: &[Changed],
    place: &Place<'_>,
) -> Value {
    let files = changed.iter().map(|changed| {
        let source = &compilation.files[changed.file];
        let edits = changed.changes.iter().map(|change| {
            let range = text::range(source.text(), change.range, place.encoding);
            json!({ "range": reply::range(range), "newText": change.text })
        });
        ((place.address_of)(source.path()), edits.collect())
    });
    let files: Map<_, _> = files.collect();
    json!({
        "title": title,
        "kind": "quickfix",
        // The editor can apply the only answer to a problem with one key.
        "isPreferred": rank == Rank::Only,
        "edit": { "changes": files },
    })
}
