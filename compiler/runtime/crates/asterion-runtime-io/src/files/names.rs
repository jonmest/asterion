//! Paths as text (PRG-53). A path of Linux is bytes, and text is UTF-8. Bytes that are no UTF-8 are
//! written as a zero character and two digits, which no path of Linux can have, so every path has one
//! text and the text leads back to it.

use std::ffi::{OsStr, OsString};
use std::fmt::Write;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

/// The text of a path or a name.
pub(crate) fn text(path: &OsStr) -> String {
    let mut text = String::with_capacity(path.len());
    for chunk in path.as_bytes().utf8_chunks() {
        text.push_str(chunk.valid());
        for byte in chunk.invalid() {
            // Writing to a `String` cannot fail.
            write!(text, "\0{byte:02x}").ok();
        }
    }
    text
}

/// The path that a text stands for, or `None` if it stands for none.
#[must_use]
pub fn path(text: &str) -> Option<PathBuf> {
    bytes(text).map(PathBuf::from)
}

/// The bytes that a text stands for, or `None` if it stands for none.
pub(crate) fn bytes(text: &str) -> Option<OsString> {
    if !text.contains('\0') {
        return Some(OsString::from(text));
    }
    let mut parts = text.split('\0');
    let mut bytes = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        let (digits, rest) = part.split_at_checked(2)?;
        bytes.push(u8::from_str_radix(digits, 16).ok()?);
        bytes.extend_from_slice(rest.as_bytes());
    }
    let path = OsString::from_vec(bytes);
    // Another text for a path that has one, such as `\02f` for `/`, would get around every look at
    // the text.
    (self::text(&path) == text).then_some(path)
}

/// The path of a name in a folder.
pub(super) fn within(folder: &str, name: &str) -> String {
    let between = if folder.ends_with('/') || folder.is_empty() {
        ""
    } else {
        "/"
    };
    format!("{folder}{between}{name}")
}

/// Whether a name fits one of the patterns of `leave_out`. The function `path.matches` of the library
/// says the same.
pub(super) fn fits_one(name: &str, patterns: &[String]) -> bool {
    let name: Vec<char> = name.chars().collect();
    patterns.iter().any(|pattern| {
        let pattern: Vec<char> = pattern.chars().collect();
        fits(&name, &pattern)
    })
}

/// Whether a name fits a pattern with `*`, `?`, and `[a-z]`. After a `*`, only the last one is tried
/// again, so the time is at most the product of the two lengths.
fn fits(name: &[char], pattern: &[char]) -> bool {
    if name.first() == Some(&'.') && pattern.first() != Some(&'.') {
        return false;
    }
    let (mut at, mut of) = (0, 0);
    let mut again = None;
    while let Some(character) = name.get(at) {
        let rest = pattern.get(of..).unwrap_or_default();
        if rest.first() == Some(&'*') {
            again = Some((at, of));
            of += 1;
            continue;
        }
        if let Some(length) = one(*character, rest) {
            at += 1;
            of += length;
            continue;
        }
        let Some((from, star)) = again else {
            return false;
        };
        again = Some((from + 1, star));
        (at, of) = (from + 1, star + 1);
    }
    let rest = pattern.get(of..).unwrap_or_default();
    rest.iter().all(|character| *character == '*')
}

/// The length of the part at the start of a pattern that stands for one character, if the character
/// fits it.
fn one(character: char, pattern: &[char]) -> Option<usize> {
    match pattern {
        ['?', ..] => Some(1),
        ['[', rest @ ..] => match set(rest) {
            Some((inside, length)) => is_in(character, inside).then_some(length + 2),
            None => (character == '[').then_some(1),
        },
        [first, ..] => (character == *first).then_some(1),
        [] => None,
    }
}

/// What is between `[` and `]`, and its length. A `]` that comes first is part of it.
fn set(rest: &[char]) -> Option<(&[char], usize)> {
    let start = usize::from(rest.first() == Some(&'!'));
    let end = rest
        .iter()
        .skip(start + 1)
        .position(|found| *found == ']')?;
    let length = start + 1 + end;
    Some((rest.get(..length)?, length))
}

/// Whether a character is in a set such as `a-z_`, or not in one such as `!0-9`.
fn is_in(character: char, set: &[char]) -> bool {
    let (is_other, mut set) = match set {
        ['!', rest @ ..] => (true, rest),
        _ => (false, set),
    };
    let mut is_found = false;
    while let [first, rest @ ..] = set {
        let (last, after) = match rest {
            ['-', last, after @ ..] => (last, after),
            _ => (first, rest),
        };
        is_found |= (*first..=*last).contains(&character);
        set = after;
    }
    is_found != is_other
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::path::PathBuf;

    use super::{fits_one, path, text};

    // [PRG-53]
    #[test]
    fn every_name_has_one_text_that_leads_back_to_it() {
        let name = OsStr::from_bytes(b"r\xe9 \xff\xfe.txt");
        assert_eq!(text(name), "r\0e9 \0ff\0fe.txt");
        assert_eq!(path(&text(name)), Some(PathBuf::from(name)));
        assert_eq!(path("a/b"), Some(PathBuf::from("a/b")));
        for wrong in ["a\0", "a\x002f", "\x002e\x002e", "\0c3\0a9", "\0FF", "\0é"] {
            assert_eq!(path(wrong), None, "{wrong:?}");
        }
    }

    // [PRG-53]
    #[test]
    fn names_fit_the_patterns_that_they_fit_in_the_library() {
        let cases =
            include_str!("../../../../../../tests/conformance/programs/PRG_113_patterns.ast");
        let mut count = 0;
        let lines = cases
            .lines()
            .filter_map(|line| line.strip_prefix("  \"")?.strip_suffix("\","));
        let lines = lines.filter(|line| line.starts_with("yes ") || line.starts_with("no "));
        for line in lines {
            let parts: Vec<&str> = line.split(' ').collect();
            let [answer, name, pattern] = parts[..] else {
                panic!("{line}")
            };
            if name.contains('/') || pattern.contains(['/', '{']) || pattern == "**" {
                continue;
            }
            let fits = fits_one(name, &[pattern.to_owned()]);
            assert_eq!(fits, answer == "yes", "{line}");
            count += 1;
        }
        assert!(count > 20);
    }
}
