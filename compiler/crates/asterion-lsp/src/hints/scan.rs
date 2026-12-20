//! Scans source text around expression ranges without parsing it again.

use asterion_span::{TextRange, TextSize};

/// The range of the last name in `range` that is written as `name`.
pub(super) fn last_identifier(text: &str, range: TextRange, name: &str) -> Option<TextRange> {
    let mut at = usize::from(range.start());
    let end = usize::from(range.end());
    let mut found = None;
    while at < end {
        at = skip_trivia(text, at, end)?;
        if at >= end {
            break;
        }
        let rest = text.get(at..end)?;
        let character = rest.chars().next()?;
        if is_name_character(character) {
            let length = identifier_end(rest);
            let token = rest.get(..length)?;
            if token == name {
                found = byte_range(at, at.checked_add(length)?);
            }
            at = at.checked_add(length)?;
        } else {
            at = at.checked_add(character.len_utf8())?;
        }
    }
    found
}

/// The range of the name after a dot that comes after `at`, as in `items.slice`.
pub(super) fn after_dot(text: &str, mut at: usize, end: usize, name: &str) -> Option<TextRange> {
    loop {
        at = skip_trivia(text, at, end)?;
        if at >= end {
            return None;
        }
        let rest = text.get(at..end)?;
        if rest.starts_with(')') {
            at = at.checked_add(1)?;
        } else {
            break;
        }
    }
    let rest = text.get(at..end)?;
    if !rest.starts_with('.') {
        return None;
    }
    at = skip_trivia(text, at.checked_add(1)?, end)?;
    let rest = text.get(at..end)?;
    let length = identifier_end(rest);
    let token = rest.get(..length)?;
    if token != name {
        return None;
    }
    byte_range(at, at.checked_add(length)?)
}

/// The place after whitespace and comments from `at`.
pub(super) fn skip_trivia(text: &str, mut at: usize, end: usize) -> Option<usize> {
    loop {
        if at >= end {
            return Some(at);
        }
        let rest = text.get(at..end)?;
        let character = rest.chars().next()?;
        if character.is_whitespace() {
            at = at.checked_add(character.len_utf8())?;
        } else if rest.starts_with("//") {
            at = rest
                .find('\n')
                .map_or(end, |newline| at.saturating_add(newline).saturating_add(1));
        } else if rest.starts_with("/*") {
            at = skip_block_comment(text, at, end)?;
        } else {
            return Some(at);
        }
    }
}

/// The place after the block comment that starts at `at`.
fn skip_block_comment(text: &str, mut at: usize, end: usize) -> Option<usize> {
    let mut depth = 0_usize;
    while at < end {
        let rest = text.get(at..end)?;
        if rest.starts_with("/*") {
            depth = depth.checked_add(1)?;
            at = at.checked_add(2)?;
        } else if rest.starts_with("*/") {
            depth = depth.checked_sub(1)?;
            at = at.checked_add(2)?;
            if depth == 0 {
                return Some(at);
            }
        } else {
            let character = rest.chars().next()?;
            at = at.checked_add(character.len_utf8())?;
        }
    }
    Some(end)
}

/// The range of an operand with the parentheses that wrap it, and how many there are.
///
/// `start` and `end` limit the search to the parent expression. The tokens between `start` and
/// the operand have to be opening parentheses and trivia, and each opening parenthesis needs a
/// closing one after the operand.
pub(super) fn parenthesized(
    text: &str,
    child: TextRange,
    start: usize,
    end: usize,
) -> Option<(TextRange, usize)> {
    let child_start = usize::from(child.start());
    let child_end = usize::from(child.end());
    if start > child_start || child_end > end {
        return None;
    }
    let begin = skip_trivia(text, start, child_start)?;
    let mut at = begin;
    let mut count = 0_usize;
    while at < child_start {
        let rest = text.get(at..child_start)?;
        if rest.starts_with('(') {
            count = count.checked_add(1)?;
            at = skip_trivia(text, at.checked_add(1)?, child_start)?;
        } else {
            return None;
        }
    }
    let mut right = child_end;
    for _ in 0..count {
        let next = skip_trivia(text, right, end)?;
        let rest = text.get(next..end)?;
        if rest.starts_with(')') {
            right = next.checked_add(1)?;
        } else {
            return None;
        }
    }
    Some((byte_range(begin, right)?, count))
}

/// The end of the name at the start of `text`.
fn identifier_end(text: &str) -> usize {
    let end = text
        .char_indices()
        .find(|(_, character)| !character.is_ascii_alphanumeric() && *character != '_');
    end.map_or(text.len(), |(index, _)| index)
}

fn is_name_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

pub(super) fn byte_range(start: usize, end: usize) -> Option<TextRange> {
    let start = TextSize::try_from(start).ok()?;
    let end = TextSize::try_from(end).ok()?;
    Some(TextRange::new(start, end))
}
