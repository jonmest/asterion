//! The texts in quotes of Rust and JavaScript.

/// A text in the code.
pub(super) struct Text {
    /// The line where it begins, from 1.
    pub(super) line: usize,
    pub(super) text: String,
}

/// Which signs a language has around a text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Quotes {
    Rust,
    JavaScript,
}

/// Where the tests of a file begin, which are left out.
const TESTS: &str = "#[cfg(test)]";

/// What is before the reason of an exception for a lint, which no user sees.
const REASON: &str = "reason = ";

/// The texts of `code` before its tests. In JavaScript, a text ends with its line, because the code has
/// regular expressions with quotes in them.
pub(super) fn of_code(code: &str, quotes: Quotes) -> Vec<Text> {
    let code = code.split(TESTS).next().unwrap_or_default();
    match quotes {
        Quotes::Rust => found(code, 1, quotes),
        Quotes::JavaScript => {
            let lines = code.lines().zip(1..);
            lines
                .flat_map(|(line, number)| found(line, number, quotes))
                .collect()
        }
    }
}

fn found(code: &str, first_line: usize, quotes: Quotes) -> Vec<Text> {
    let mut texts = Vec::new();
    let mut rest = code;
    let mut line = first_line;
    while let Some(letter) = rest.chars().next() {
        let taken = if rest.starts_with("//") {
            rest.find('\n').unwrap_or(rest.len())
        } else if let Some((opening, closing)) = raw(rest, quotes) {
            let inside = rest.get(opening..).unwrap_or_default();
            let end = inside.find(&closing).unwrap_or(inside.len());
            add(&mut texts, line, inside.get(..end), code, rest);
            (opening + end + closing.len()).min(rest.len())
        } else if letter == '"' || letter == '`' && quotes == Quotes::JavaScript {
            let end = end_of_text(rest, letter);
            add(&mut texts, line, rest.get(1..end), code, rest);
            (end + 1).min(rest.len())
        } else if letter == '\'' && quotes == Quotes::Rust {
            length_of_character(rest)
        } else {
            letter.len_utf8()
        };
        let (passed, after) = rest.split_at_checked(taken).unwrap_or((rest, ""));
        line += passed.matches('\n').count();
        rest = after;
    }
    texts
}

/// Adds a text, unless it is the reason of an exception.
fn add(texts: &mut Vec<Text>, line: usize, text: Option<&str>, code: &str, rest: &str) {
    let before = code.get(..code.len() - rest.len()).unwrap_or_default();
    if let Some(text) = text
        && !before.ends_with(REASON)
    {
        // A long text goes on in the next line after a backslash, without the spaces before it.
        let mut parts = text.split("\\\n");
        let first = parts.next().unwrap_or_default().to_owned();
        let text = parts.fold(first, |text, part| text + part.trim_start());
        texts.push(Text { line, text });
    }
}

/// How long the start of a text such as `r#"` is, and what ends it, if one begins here.
fn raw(rest: &str, quotes: Quotes) -> Option<(usize, String)> {
    let signs = rest.strip_prefix('r').filter(|_| quotes == Quotes::Rust)?;
    let inside = signs.trim_start_matches('#');
    let count = signs.len() - inside.len();
    inside
        .starts_with('"')
        .then(|| (count + 2, format!("\"{}", "#".repeat(count))))
}

/// Where the quote is that closes the text at the start of `rest`.
fn end_of_text(rest: &str, quote: char) -> usize {
    let mut is_escaped = false;
    let mut letters = rest.char_indices().skip(1);
    let end = letters.find(|(_, letter)| {
        let is_end = *letter == quote && !is_escaped;
        is_escaped = *letter == '\\' && !is_escaped;
        is_end
    });
    end.map_or(rest.len(), |(end, _)| end)
}

/// How much of the code a character such as `'"'` takes. A lifetime has no second quote.
fn length_of_character(rest: &str) -> usize {
    let mut letters = rest.char_indices().skip(1);
    match letters.next() {
        // What follows the backslash is never the end.
        Some((_, '\\')) => {
            let end = letters.skip(1).find(|(_, letter)| *letter == '\'');
            end.map_or(1, |(end, _)| end + 1)
        }
        Some(_) => match letters.next() {
            Some((end, '\'')) => end + 1,
            Some(_) | None => 1,
        },
        None => 1,
    }
}
