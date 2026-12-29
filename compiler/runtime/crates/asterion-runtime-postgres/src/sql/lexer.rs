//! The words of SQL. What stands in quotes and in comments is not one, so a word that is found is
//! one that the server reads as such.

use std::iter;

/// A piece of the text of a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Piece<'text> {
    /// A keyword or a name without quotes, or a number.
    Word(&'text str),
    /// One character that is none of the others.
    Symbol(char),
    /// Text or a name in quotes, or text between `$$`.
    Quoted,
    /// Spaces and comments.
    Space,
}

/// A piece and where it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Placed<'text> {
    pub(super) piece: Piece<'text>,
    /// The number of bytes before it.
    pub(super) start: usize,
    /// The same with its own bytes.
    pub(super) end: usize,
}

/// All pieces of a text, in order.
pub(super) fn pieces(text: &str) -> impl Iterator<Item = Placed<'_>> {
    let mut start = 0;
    iter::from_fn(move || {
        let rest = text.get(start..)?;
        let first = rest.chars().next()?;
        let (piece, length) = piece(rest, first);
        // A piece has at least its first character, so this ends.
        let end = start + length.max(first.len_utf8());
        let placed = Placed { piece, start, end };
        start = end;
        Some(placed)
    })
}

/// The words of a text, in order.
pub(super) fn words(text: &str) -> impl Iterator<Item = &str> {
    pieces(text).filter_map(|placed| match placed.piece {
        Piece::Word(word) => Some(word),
        Piece::Symbol(_) | Piece::Quoted | Piece::Space => None,
    })
}

/// The piece at the start of a text, and its length in bytes.
fn piece(rest: &str, first: char) -> (Piece<'_>, usize) {
    if first.is_whitespace() {
        let end = rest.find(|character: char| !character.is_whitespace());
        return (Piece::Space, end.unwrap_or(rest.len()));
    }
    if rest.starts_with("--") {
        return (Piece::Space, rest.find('\n').unwrap_or(rest.len()));
    }
    if rest.starts_with("/*") {
        return (Piece::Space, comment(rest));
    }
    match first {
        '\'' | '"' => return (Piece::Quoted, quoted(rest, first, None)),
        '$' => {
            if let Some(length) = dollars(rest) {
                return (Piece::Quoted, length);
            }
        }
        _ if is_of_word(first) => {
            let length = rest
                .find(|character| !is_of_word(character) && character != '$')
                .unwrap_or(rest.len());
            let word = rest.get(..length).unwrap_or(rest);
            let after = rest.get(length..).unwrap_or("");
            // `E'..'` has `\` before a quote that does not end it.
            if word.eq_ignore_ascii_case("e") && after.starts_with('\'') {
                return (Piece::Quoted, length + quoted(after, '\'', Some('\\')));
            }
            return (Piece::Word(word), length);
        }
        _ => {}
    }
    (Piece::Symbol(first), first.len_utf8())
}

fn is_of_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// The length of a comment, which can have others inside of it.
fn comment(rest: &str) -> usize {
    let mut depth = 0_usize;
    let mut before = ' ';
    for (at, character) in rest.char_indices() {
        match (before, character) {
            ('/', '*') => {
                depth += 1;
                before = ' ';
            }
            ('*', '/') => {
                depth -= 1;
                if depth == 0 {
                    return at + 1;
                }
                before = ' ';
            }
            _ => before = character,
        }
    }
    rest.len()
}

/// The length of a text in quotes. Two quotes are one of the text.
fn quoted(rest: &str, quote: char, escape: Option<char>) -> usize {
    let mut characters = rest.char_indices().skip(1).peekable();
    while let Some((at, character)) = characters.next() {
        if Some(character) == escape {
            characters.next();
        } else if character == quote && characters.next_if(|(_, next)| *next == quote).is_none() {
            return at + quote.len_utf8();
        }
    }
    rest.len()
}

/// The length of a text between `$$`, or `$name$`, or `None` if it is something else, such as `$1`.
fn dollars(rest: &str) -> Option<usize> {
    let after = rest.strip_prefix('$')?;
    let name = after.find('$')?;
    let is_name = after.get(..name)?.chars().all(is_of_word)
        && !after.starts_with(|first: char| first.is_ascii_digit());
    if !is_name {
        return None;
    }
    let mark = rest.get(..name + 2)?;
    let inside = rest.get(mark.len()..)?;
    let end = inside.find(mark).map(|end| end + 2 * mark.len());
    Some(end.unwrap_or(rest.len()))
}

#[cfg(test)]
mod tests {
    use super::{pieces, words};

    fn found(text: &str) -> Vec<&str> {
        words(text).collect()
    }

    // [PRG-125]
    #[test]
    fn a_word_in_quotes_or_in_a_comment_is_none() {
        assert_eq!(
            found("select a, 'begin', \"commit\" -- rollback\nfrom b1"),
            ["select", "a", "from", "b1"]
        );
        assert_eq!(found("a /* b /* c */ d */ e /* f"), ["a", "e"]);
        assert_eq!(
            found("$$ a $$ b $x$ c $$ d $x$ e $1 f"),
            ["b", "e", "1", "f"]
        );
        assert_eq!(found(r"E'it\'s' a 'b\' c '' d"), ["a", "c", "d"]);
        assert_eq!(found("'it''s' a \"b\"\"c\" d 'e"), ["a", "d"]);
        assert_eq!(found("æøå_1$ x$y$ z"), ["æøå_1$", "x$y$", "z"]);
    }

    // [PRG-125]
    #[test]
    fn the_pieces_of_a_text_are_all_of_it() {
        for text in [
            "",
            "$",
            "$$",
            "$a",
            "'",
            "/*",
            "/",
            "*/",
            "--",
            "å'å'å;$å$;$å$å",
            "/*/",
        ] {
            let mut end = 0;
            for placed in pieces(text) {
                assert_eq!(placed.start, end, "{text}");
                end = placed.end;
            }
            assert_eq!(end, text.len(), "{text}");
        }
    }
}
