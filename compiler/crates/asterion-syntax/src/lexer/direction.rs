//! Signs that turn the direction of text around, so that code looks different from what it does (LEX-26).

use asterion_span::{TextRange, TextSize};
use asterion_spec::SpecRule;

use super::token::Token;
use crate::{SyntaxError, SyntaxFix, SyntaxKind};

/// The first byte of all of these signs in UTF-8, which few other signs have.
const FIRST: u8 = 0xe2;

/// Whether a sign begins or ends another direction.
pub(super) fn turns(character: char) -> bool {
    matches!(character, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// An error for each such sign, wherever it stands. `tokens` are the pieces of `text`.
pub(crate) fn errors(text: &str, tokens: &[Token]) -> Vec<SyntaxError> {
    if text.is_ascii() {
        return Vec::new();
    }
    let places = text.bytes().enumerate().filter(|(_, byte)| *byte == FIRST);
    let signs = places.filter_map(|(place, _)| {
        let sign = text.get(place..)?.chars().next()?;
        turns(sign).then_some((place, sign))
    });
    signs
        .filter_map(|(place, sign)| {
            let start = TextSize::try_from(place).ok()?;
            Some(error(
                sign,
                TextRange::at(start, TextSize::of(sign)),
                tokens,
            ))
        })
        .collect()
}

fn error(sign: char, range: TextRange, tokens: &[Token]) -> SyntaxError {
    let number = u32::from(sign);
    let message = format!(
        "U+{number:04X} turns the direction of the text after it around, so code looks different from what \
         it does: leave it out, or write `\\u{{{number:x}}}` in a string"
    );
    let mut error = SyntaxError::new(SpecRule::LEX_26, range, message);
    if has_escapes(range.start(), tokens) {
        error.fix = Some(SyntaxFix::to(&format!("\\u{{{number:x}}}"), range));
    }
    error
}

/// Whether an escape has a meaning at a place: in a character, and in a string between `"`.
fn has_escapes(place: TextSize, tokens: &[Token]) -> bool {
    let after = tokens.partition_point(|token| token.range.start() <= place);
    let mut before = tokens.iter().take(after).rev();
    match before.next().map(|token| token.kind) {
        Some(SyntaxKind::Char) => true,
        Some(SyntaxKind::StringText) => {
            let quotes = [SyntaxKind::Quote, SyntaxKind::RawQuote];
            let opened = before.find(|token| quotes.contains(&token.kind));
            opened.is_some_and(|token| token.kind == SyntaxKind::Quote)
        }
        _ => false,
    }
}
