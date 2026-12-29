//! Changes of the text of several files, and what they do to places in them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use asterion_span::{TextRange, TextSize};
use serde_json::{Map, Value, json};

use crate::reply;
use crate::text::{self, Encoding};
use crate::uri;
use crate::workspace::Workspace;

/// A part of a text, and what takes its place.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Change {
    pub(crate) start: TextSize,
    pub(crate) end: TextSize,
    pub(crate) text: String,
}

/// A file or folder that gets another path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Moved {
    pub(crate) from: PathBuf,
    pub(crate) to: PathBuf,
}

impl Moved {
    /// The new path of a file, if it is this one or in this folder.
    pub(crate) fn path_of(&self, path: &Path) -> Option<PathBuf> {
        let below = path.strip_prefix(&self.from).ok()?;
        // Joining an empty path would add a slash.
        Some(if below.as_os_str().is_empty() {
            self.to.clone()
        } else {
            self.to.join(below)
        })
    }
}

/// The changes of one file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Changed {
    /// Its text before them.
    source: String,
    /// The changes, by their place. None of them overlap.
    changes: BTreeMap<TextSize, Change>,
}

/// The changes of all files, and the files that get another path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Edits {
    files: BTreeMap<String, Changed>,
    pub(crate) moved: Vec<Moved>,
}

/// A place after the changes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Spot {
    pub(crate) path: String,
    pub(crate) start: TextSize,
    pub(crate) length: TextSize,
}

/// Which of the two names that a change writes, as in `width: side`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    First,
    Second,
}

impl Edits {
    /// Replaces `range` in the file at `path`, whose text is `source` now.
    pub(crate) fn replace(&mut self, path: &str, source: &str, range: TextRange, text: String) {
        let file = self
            .files
            .entry(path.to_owned())
            .or_insert_with(|| Changed {
                source: source.to_owned(),
                changes: BTreeMap::new(),
            });
        let change = Change {
            start: range.start(),
            end: range.end(),
            text,
        };
        file.changes.insert(range.start(), change);
    }

    /// The text of a file after the changes, if it has any.
    pub(crate) fn text_of(&self, path: &str) -> Option<String> {
        let file = self.files.get(path)?;
        let mut text = file.source.clone();
        for change in file.changes.values().rev() {
            let range = usize::from(change.start)..usize::from(change.end);
            if text.get(range.clone()).is_some() {
                text.replace_range(range, &change.text);
            }
        }
        Some(text)
    }

    /// The path of a file after the changes.
    pub(crate) fn path_of(&self, path: &str) -> String {
        let mut moved = self.moved.iter();
        let new = moved.find_map(|moved| moved.path_of(Path::new(path)));
        new.map_or_else(|| path.to_owned(), |new| new.to_string_lossy().into_owned())
    }

    /// Where a name is after the changes. If a change wrote two names in its place, `part` says
    /// which one.
    pub(crate) fn after(&self, path: &str, range: TextRange, part: Part) -> Spot {
        let changes = self.files.get(path);
        let changes = || changes.into_iter().flat_map(|file| file.changes.values());
        let mut start = u32::from(range.start());
        let before = changes().filter(|change| change.end <= range.start());
        for change in before {
            start += length(&change.text);
            start -= u32::from(change.end - change.start);
        }
        let mut length_after = u32::from(range.len());
        let mut own = changes().filter(|_| !range.is_empty());
        if let Some(change) = own.find(|change| change.start == range.start()) {
            let (first, second) = change.text.split_once(": ").unwrap_or((&change.text, ""));
            if part == Part::First || second.is_empty() {
                length_after = length(first);
            } else {
                start += length(first) + 2;
                length_after = length(second);
            }
        }
        Spot {
            path: self.path_of(path),
            start: start.into(),
            length: length_after.into(),
        }
    }

    /// The changes of texts as the protocol writes them (`WorkspaceEdit`). `None` if there are none.
    pub(crate) fn text_answer(&self, workspace: &Workspace, encoding: Encoding) -> Option<Value> {
        let changes: Map<_, _> = self.written(workspace, encoding).collect();
        (!changes.is_empty()).then(|| json!({ "changes": changes }))
    }

    /// The changes of texts and files as the protocol writes them.
    pub(crate) fn answer(&self, workspace: &Workspace, encoding: Encoding) -> Value {
        if self.moved.is_empty() {
            let answer = self.text_answer(workspace, encoding);
            return answer.unwrap_or_else(|| json!({ "changes": {} }));
        }
        // The texts change before the files do, so they have their old addresses.
        let files = self.written(workspace, encoding).map(|(uri, edits)| {
            json!({ "textDocument": { "uri": uri, "version": null }, "edits": edits })
        });
        let moved = self.moved.iter().map(|moved| {
            let from = workspace.address(&moved.from.to_string_lossy());
            json!({ "kind": "rename", "oldUri": from, "newUri": uri::from_path(&moved.to) })
        });
        json!({ "documentChanges": files.chain(moved).collect::<Vec<_>>() })
    }

    /// The address of each file with its changes.
    fn written(
        &self,
        workspace: &Workspace,
        encoding: Encoding,
    ) -> impl Iterator<Item = (String, Value)> {
        self.files.iter().map(move |(path, file)| {
            let edits = file.changes.values().map(|change| {
                let range = TextRange::new(change.start, change.end);
                let range = text::range(file.source.as_str(), range, encoding);
                json!({ "range": reply::range(range), "newText": change.text })
            });
            (workspace.address(path), Value::Array(edits.collect()))
        })
    }
}

fn length(text: &str) -> u32 {
    u32::try_from(text.len()).unwrap_or(u32::MAX)
}
