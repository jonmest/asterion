//! The programs in the texts of Rust code, such as those of tests and templates.

use crate::places::Piece;

/// What a text has that is a program.
const SIGNS: [&str; 6] = ["fn ", "import std", "import ", "let ", "test \"", "extern "];

/// Each text that looks like a program.
pub(crate) fn pieces(text: &str) -> Vec<Piece> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(rest) = text.get(at..)
        && let Some(letter) = rest.chars().next()
    {
        let (piece, length) = if rest.starts_with("//") {
            (None, rest.find('\n').unwrap_or(rest.len()))
        } else if let Some(length) = character(rest) {
            (None, length)
        } else if letter == '"' {
            let (piece, length) = quoted(rest, at);
            (Some(piece), length)
        } else if let Some((start, end, length)) = raw(rest) {
            let mut piece = Piece::default();
            piece.copy(text, at + start..at + end);
            (Some(piece), length)
        } else {
            (None, letter.len_utf8())
        };
        found.extend(piece.filter(looks_like_code));
        at += length.max(1);
    }
    found
}

fn looks_like_code(piece: &Piece) -> bool {
    let code = piece.code.as_str();
    let mut lines = code.lines().map(str::trim_start);
    lines.any(|line| SIGNS.iter().any(|sign| line.starts_with(sign)) || line.starts_with("pub "))
}

/// The length of a character between `'`, which can be a quote.
fn character(rest: &str) -> Option<usize> {
    let inside = rest.strip_prefix('\'')?;
    let mut letters = inside.char_indices();
    let (_, first) = letters.next()?;
    if first == '\\' {
        letters.next()?;
        return Some(1 + letters.find(|(_, letter)| *letter == '\'')?.0 + 1);
    }
    // Without a `'` after it, it is the name of a lifetime.
    let (end, _) = letters.next().filter(|(_, letter)| *letter == '\'')?;
    Some(1 + end + 1)
}

/// The place of the content of `r#"..."#`, and the length of all of it.
fn raw(rest: &str) -> Option<(usize, usize, usize)> {
    let marks = rest.strip_prefix('r')?;
    let count = marks.len() - marks.trim_start_matches('#').len();
    let content = marks.get(count..)?.strip_prefix('"')?;
    let close = format!("\"{}", "#".repeat(count));
    let length = content.find(&close)?;
    let start = 1 + count + 1;
    Some((start, start + length, start + length + close.len()))
}

/// The content of a text between quotes, which begins at `at`, and the length of all of it.
fn quoted(rest: &str, at: usize) -> (Piece, usize) {
    let mut piece = Piece::quoted();
    let mut letters = rest.char_indices().skip(1).peekable();
    while let Some((place, letter)) = letters.next() {
        if letter == '"' {
            return (piece, place + 1);
        }
        if letter != '\\' {
            piece.letter(letter, at + place);
            continue;
        }
        let Some((_, kind)) = letters.next() else {
            break;
        };
        if kind == '\n' {
            // The text goes on at the next word.
            while letters.next_if(|(_, next)| next.is_whitespace()).is_some() {}
            continue;
        }
        if kind == 'u' {
            // No name has such a letter.
            letters.by_ref().find(|(_, next)| *next == '}');
        }
        // It is as long as two letters in the file, so a change can only end before or after it.
        piece.letter(meant(kind), at + place);
    }
    (piece, rest.len())
}

fn meant(kind: char) -> char {
    match kind {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        'u' | '0' => ' ',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::pieces;

    #[test]
    fn a_program_is_found_with_the_places_of_its_letters() {
        let text = "let quote = '\"'; // \"fn no\"\n\
                    run(\"import std/a\\nfn main() \\\n   {}\", 'a');\n\
                    raw(r#\"fn b() { \"x\" }\"#); let _: &'static str = \"word\";\n";
        let found = pieces(text);
        let codes: Vec<_> = found.iter().map(|piece| piece.code.as_str()).collect();
        assert_eq!(codes, ["import std/a\nfn main() {}", "fn b() { \"x\" }"]);
        let main = found.first().unwrap();
        assert_eq!(main.place("import std/a\nfn ".len()), text.find("main()"));
        assert_eq!(
            main.place("import std/a\nfn main() ".len()),
            text.find("{}")
        );
        assert_eq!(main.written("a\n\"b\""), "a\\n\\\"b\\\"");
    }
}
