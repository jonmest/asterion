//! Finding the blocks of a document, with the comments above them.

use std::mem;

/// A block between two lines of backquotes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Block {
    /// The number of its first line.
    pub(super) line: usize,
    /// What stands after the backquotes, such as `ml`.
    pub(super) language: String,
    pub(super) code: String,
    /// What the comments right above it say, such as `goes on`.
    pub(super) marks: Vec<String>,
}

impl Block {
    /// What follows `name: ` in a comment above the block.
    pub(super) fn mark(&self, name: &str) -> Option<&str> {
        let mut marks = self.marks.iter();
        marks.find_map(|mark| mark.strip_prefix(name)?.strip_prefix(": "))
    }

    pub(super) fn has_mark(&self, mark: &str) -> bool {
        self.marks.iter().any(|other| other == mark)
    }
}

/// All blocks of a document.
pub(super) fn find(markdown: &str) -> Vec<Block> {
    let mut found = Vec::new();
    let mut marks: Vec<String> = Vec::new();
    let mut lines = (1..).zip(markdown.lines());
    while let Some((number, line)) = lines.next() {
        let start = line.trim_start();
        if let Some(comment) = start.strip_prefix("<!-- ") {
            let mut text = comment.to_owned();
            while !text.ends_with("-->") {
                let Some((_, line)) = lines.next() else { break };
                text.push('\n');
                text.push_str(line);
            }
            marks.push(text.trim_end_matches("-->").trim_end().to_owned());
        } else if let Some(language) = start.strip_prefix("```") {
            let indent = line.len() - start.len();
            let code = lines.by_ref().map(|(_, line)| line);
            let code = code.take_while(|line| line.trim_start() != "```");
            let code = code.flat_map(|line| [line.get(indent..).unwrap_or_default(), "\n"]);
            found.push(Block {
                line: number + 1,
                language: language.to_owned(),
                code: code.collect(),
                marks: mem::take(&mut marks),
            });
        } else {
            marks.clear();
        }
    }
    found
}

// [GRD-19]
#[test]
fn comments_right_above_a_block_belong_to_it() {
    let text = "<!-- a: b -->\n\n```ml\nx\n```\n<!-- with\nlet y = 1\n-->\n<!-- goes on -->\n  ```ml\n  y\n  ```\n";
    let block = |line, code: &str, marks: &[&str]| Block {
        line,
        language: "ml".to_owned(),
        code: code.to_owned(),
        marks: marks.iter().map(|&mark| mark.to_owned()).collect(),
    };
    let expected = [
        block(4, "x\n", &[]),
        block(11, "y\n", &["with\nlet y = 1", "goes on"]),
    ];
    assert_eq!(find(text), expected);
}
