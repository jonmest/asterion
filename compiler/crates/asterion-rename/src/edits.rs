//! Changes of a text.

/// One change, at places in bytes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Edit {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) text: String,
}

/// A place that needs a person, and why.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Note {
    pub(crate) at: usize,
    pub(crate) text: String,
}

/// What a text needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Changes {
    pub(crate) edits: Vec<Edit>,
    pub(crate) notes: Vec<Note>,
}

impl Changes {
    pub(crate) fn edit(&mut self, start: usize, end: usize, text: impl Into<String>) {
        self.edits.push(Edit {
            start,
            end,
            text: text.into(),
        });
    }

    pub(crate) fn note(&mut self, at: usize, text: impl Into<String>) {
        self.notes.push(Note {
            at,
            text: text.into(),
        });
    }

    /// Adds others whose places are `offset` further, if there is no offset for a place, the change
    /// is left out and noted.
    pub(crate) fn add(&mut self, others: Self, place: &dyn Fn(usize) -> Option<usize>) {
        for edit in others.edits {
            // What is after the last character that stays is not after a line break of the file.
            let start = place(edit.start);
            let end = if edit.end > edit.start {
                place(edit.end - 1).map(|last| last + 1)
            } else {
                start
            };
            if let (Some(start), Some(end)) = (start, end) {
                self.edit(start, end, edit.text);
            } else if let Some(at) = start.or(end) {
                self.note(
                    at,
                    format!("this could not be written: `{}`", edit.text.trim()),
                );
            }
        }
        for note in others.notes {
            if let Some(at) = place(note.at) {
                self.note(at, note.text);
            }
        }
    }

    /// The text with all changes. Of two that say something else about one place, the first one is
    /// made, and the other becomes a note.
    pub(crate) fn applied(&mut self, text: &str) -> String {
        self.edits.sort();
        self.edits.dedup();
        let mut out = String::new();
        let mut at = 0;
        for edit in &self.edits {
            if edit.start < at {
                let text = format!("two changes are at one place: `{}`", edit.text.trim());
                self.notes.push(Note {
                    at: edit.start,
                    text,
                });
                continue;
            }
            out.push_str(text.get(at..edit.start).unwrap_or_default());
            out.push_str(&edit.text);
            at = edit.end;
        }
        out.push_str(text.get(at..).unwrap_or_default());
        self.notes.sort();
        self.notes.dedup();
        out
    }

    /// Adds a comment above each line that needs a person. Only a file with code gets them, and not
    /// a text in another file.
    pub(crate) fn mark(&mut self, text: &str) {
        for note in &self.notes {
            let mut start = line_start(text, note.at);
            // An example in a comment stays one.
            let own = text.get(start..).unwrap_or_default();
            if own.trim_start().starts_with("//") {
                continue;
            }
            // A comment that describes something stays directly before it.
            while let Some(before) = start.checked_sub(1).map(|end| line_start(text, end))
                && let Some(line) = text.get(before..start)
                && line.trim_start().starts_with("///")
            {
                start = before;
            }
            let line = text.get(start..).unwrap_or_default();
            let indent: String = line.chars().take_while(|letter| *letter == ' ').collect();
            self.edits.push(Edit {
                start,
                end: start,
                text: format!("{indent}// {MARK}: {}\n", note.text),
            });
        }
    }
}

/// How the comment begins that a person looks for.
pub(crate) const MARK: &str = "RENAME";

/// The start of the line of a place.
fn line_start(text: &str, at: usize) -> usize {
    let before = text.get(..at).unwrap_or_default();
    before.rfind('\n').map_or(0, |found| found + 1)
}

/// The number of the line of a place.
pub(crate) fn line_of(text: &str, at: usize) -> usize {
    text.bytes().take(at).filter(|byte| *byte == b'\n').count() + 1
}

#[cfg(test)]
mod tests {
    use super::{Changes, line_of};

    #[test]
    fn changes_are_made_in_the_order_of_the_text() {
        let text = "one\n  two\n";
        let mut changes = Changes::default();
        changes.edit(6, 9, "2");
        changes.edit(0, 3, "1");
        changes.edit(0, 3, "1");
        changes.note(6, "look");
        changes.mark(text);
        assert_eq!(changes.applied(text), "1\n  // RENAME: look\n  2\n");
        assert_eq!(line_of(text, 6), 2);
    }

    #[test]
    fn a_mark_does_not_come_between_a_comment_and_what_it_describes() {
        let text = "/// One.\n/// More.\nfn one()\n/// two()\n";
        let mut changes = Changes::default();
        changes.note(text.find("one").unwrap(), "look");
        changes.note(text.find("two").unwrap(), "look");
        changes.mark(text);
        let marked = format!("// RENAME: look\n{text}");
        assert_eq!(changes.applied(text), marked);
    }

    #[test]
    fn of_two_changes_at_one_place_a_person_makes_the_second() {
        let mut changes = Changes::default();
        changes.edit(0, 3, "a");
        changes.edit(1, 2, "b");
        assert_eq!(changes.applied("one"), "a");
        assert_eq!(changes.notes.len(), 1);
    }

    #[test]
    fn places_of_a_part_are_those_of_the_file() {
        let mut part = Changes::default();
        part.edit(0, 1, "x");
        part.edit(1, 2, "y");
        let mut whole = Changes::default();
        whole.add(part, &|at| (at == 0).then_some(10));
        assert_eq!(whole.edits.len(), 1);
        assert_eq!(whole.applied("0123456789a"), "0123456789x");
    }
}
