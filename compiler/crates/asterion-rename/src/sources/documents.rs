//! The code in documents. A block can go on from the one before it, and a comment before a block can
//! hold code that readers do not see:
//!
//! ```text
//! <!-- goes on -->
//! <!-- with
//! import std/clock with Duration
//! -->
//! ```

use std::ops::Range;

use crate::places::Piece;
use crate::sources::parts::Parts;

/// Each block, as a module with what it goes on from.
pub(crate) fn pieces(text: &str) -> Vec<Piece> {
    let mut found = Vec::new();
    let mut parts = Parts::default();
    let mut reader = Reader {
        text,
        lines: lines(text),
        next: 0,
    };
    let mut goes_on = false;
    let mut hidden = Vec::new();
    while let Some(line) = reader.take() {
        let bare = reader.bare(&line);
        if let Some(mark) = bare.strip_prefix("<!--") {
            goes_on |= mark.contains("goes on");
            let is_code = mark.trim() == "with";
            let inside = if mark.contains("-->") {
                Vec::new()
            } else {
                reader.until(|bare| bare.ends_with("-->"))
            };
            hidden.extend(inside.into_iter().filter(|_| is_code));
        } else if let Some(language) = bare.strip_prefix("```") {
            let block = reader.until(|bare| bare == "```");
            if language.trim() != "ml" {
                continue;
            }
            if !goes_on {
                parts = Parts::default();
            }
            parts.add(text, &hidden);
            let indent = line.len()
                - text
                    .get(line.clone())
                    .unwrap_or_default()
                    .trim_start()
                    .len();
            let block: Vec<_> = block
                .into_iter()
                .map(|line| line.start + indent.min(line.len() - 1)..line.end)
                .collect();
            parts.add(text, &block);
            found.push(parts.piece(text));
            goes_on = false;
            hidden.clear();
        } else if !bare.is_empty() {
            goes_on = false;
            hidden.clear();
        }
    }
    found
}

/// The place of each line, with its end.
fn lines(text: &str) -> Vec<Range<usize>> {
    let mut at = 0;
    let lines = text.split_inclusive('\n').map(|line| {
        let start = at;
        at += line.len();
        start..at
    });
    lines.collect()
}

struct Reader<'text> {
    text: &'text str,
    lines: Vec<Range<usize>>,
    next: usize,
}

impl Reader<'_> {
    fn take(&mut self) -> Option<Range<usize>> {
        let line = self.lines.get(self.next)?.clone();
        self.next += 1;
        Some(line)
    }

    fn bare(&self, line: &Range<usize>) -> String {
        let line = self.text.get(line.clone()).unwrap_or_default();
        line.trim().to_owned()
    }

    /// The lines up to the one that ends them, which is taken as well.
    fn until(&mut self, is_end: impl Fn(&str) -> bool) -> Vec<Range<usize>> {
        let mut inside = Vec::new();
        while let Some(line) = self.take() {
            if is_end(&self.bare(&line)) {
                break;
            }
            inside.push(line);
        }
        inside
    }
}

#[cfg(test)]
mod tests {
    use super::pieces;

    // [CMD-05]
    #[test]
    fn a_block_goes_on_from_the_one_before_it() {
        let text = "One:\n\n```ml\nimport std/a\nfn one() -> i32 {\n  1\n}\n```\n\n\
                    <!-- goes on -->\n<!-- with\nlet more = 2\n-->\n```ml\none() + more\n```\n\n\
                    ```sh\nfn\n```\n";
        let found: Vec<_> = pieces(text).into_iter().map(|piece| piece.code).collect();
        let first = "import std/a\nfn one() -> i32 {\n  1\n}\n";
        let lines = format!("{first}test \"example\" {{\nlet more = 2\none() + more\n}}\n");
        assert_eq!(found, [first, &lines]);
    }
}
