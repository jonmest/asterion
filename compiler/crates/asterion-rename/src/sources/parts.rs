//! Lines that are not a whole module: imports and declarations, and statements between them.

use std::ops::Range;

use crate::places::Piece;

/// The words that begin a declaration.
const DECLARATIONS: [&str; 10] = [
    "pub", "opaque", "local", "fn", "type", "trait", "effect", "impl", "extern", "test",
];

/// The lines of code, by where a module has them.
#[derive(Default)]
pub(super) struct Parts {
    imports: Vec<Range<usize>>,
    declarations: Vec<Range<usize>>,
    statements: Vec<Range<usize>>,
}

impl Parts {
    pub(super) fn add(&mut self, text: &str, lines: &[Range<usize>]) {
        let line_text = |line: &Range<usize>| text.get(line.clone()).unwrap_or_default();
        // The comments and empty lines that belong to what comes after them.
        let mut before = Vec::new();
        let mut goes_to = 2;
        for line in lines {
            let code = line_text(line);
            if code.starts_with("//") || code.trim().is_empty() {
                before.push(line.clone());
                continue;
            }
            let word = code
                .split(|letter: char| !letter.is_ascii_alphanumeric())
                .next();
            let word = word.unwrap_or_default();
            if code.starts_with(|first: char| !first.is_whitespace() && !")}]|".contains(first)) {
                goes_to = if word == "import" || code.starts_with("pub import") {
                    0
                } else if DECLARATIONS.contains(&word) {
                    1
                } else {
                    2
                };
            }
            let part = match goes_to {
                0 => &mut self.imports,
                1 => &mut self.declarations,
                _ => &mut self.statements,
            };
            part.append(&mut before);
            part.push(line.clone());
        }
        self.statements.append(&mut before);
    }

    /// The code as one module, whose statements are a test.
    pub(super) fn piece(&self, text: &str) -> Piece {
        let line_text = |line: &Range<usize>| text.get(line.clone()).unwrap_or_default();
        let mut piece = Piece::default();
        let mut seen: Vec<&str> = Vec::new();
        for line in &self.imports {
            // Two blocks that are one module can have the same import.
            if !seen.contains(&line_text(line)) {
                seen.push(line_text(line));
                piece.copy(text, line.clone());
            }
        }
        for line in &self.declarations {
            piece.copy(text, line.clone());
        }
        let has_code = |line| {
            let code = line_text(line).trim();
            !code.is_empty() && !code.starts_with("//")
        };
        if self.statements.iter().any(has_code) {
            piece.put("test \"example\" {\n");
            for line in &self.statements {
                piece.copy(text, line.clone());
            }
            piece.put("}\n");
        }
        piece
    }
}
