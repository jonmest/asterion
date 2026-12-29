//! Characters that change what a terminal shows. Code and names of files can come from a stranger
//! (PKG-10), and a message shows them.

use std::borrow::Cow;
use std::fmt::Write;

/// Whether a character does something to a terminal instead of standing in its line: the control
/// characters, two of which start commands of a terminal in one character, the ends of lines of
/// Unicode, and those that change the direction of text, so that it reads as something else. This
/// is the list of PRG-33, which `std/observe/log` has as well.
#[must_use]
pub fn changes_terminal(character: char) -> bool {
    matches!(
        character,
        '\0'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{61c}'
            | '\u{200e}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
    )
}

/// `text` with every such character as it is written in code, such as `\u{1b}`. Line breaks and
/// tabs stay.
#[must_use]
pub fn visible(text: &str) -> Cow<'_, str> {
    let is_hidden = |character| changes_terminal(character) && !matches!(character, '\n' | '\t');
    if !text.contains(is_hidden) {
        return Cow::Borrowed(text);
    }
    let mut shown = String::new();
    for character in text.chars() {
        if is_hidden(character) {
            let _infallible = write!(shown, "\\u{{{:x}}}", u32::from(character));
        } else {
            shown.push(character);
        }
    }
    Cow::Owned(shown)
}

#[cfg(test)]
mod tests {
    use super::visible;

    // [ARC-22]
    #[test]
    fn what_changes_a_terminal_is_shown_as_code() {
        assert_eq!(
            visible("a\u{1b}[31m\u{9b}2J\r"),
            "a\\u{1b}[31m\\u{9b}2J\\u{d}"
        );
        assert_eq!(visible("\u{202e}txt\u{2028}"), "\\u{202e}txt\\u{2028}");
        assert_eq!(visible("å \t\n…"), "å \t\n…");
    }
}
