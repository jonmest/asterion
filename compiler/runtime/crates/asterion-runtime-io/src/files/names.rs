//! Paths as text (PRG-53). A path of Linux is bytes, and text is UTF-8. Bytes that are no UTF-8 are
//! written as a zero character and two digits, which no path of Linux can have, so every path has one
//! text and the text leads back to it.

use std::ffi::{OsStr, OsString};
use std::fmt::Write;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

/// The text of a path or a name.
pub(crate) fn text(path: &OsStr) -> String {
    if let Some(text) = path.to_str() {
        return text.to_owned();
    }
    let mut text = String::with_capacity(path.len());
    push_text(&mut text, path);
    text
}

/// Adds the text of a path or a name at the end of `text`.
fn push_text(text: &mut String, path: &OsStr) {
    for chunk in path.as_bytes().utf8_chunks() {
        text.push_str(chunk.valid());
        for byte in chunk.invalid() {
            // Writing to a `String` cannot fail.
            write!(text, "\0{byte:02x}").ok();
        }
    }
}

/// The path that a text stands for, or `None` if it stands for none.
#[must_use]
pub fn path(text: &str) -> Option<PathBuf> {
    if !text.contains('\0') {
        return Some(PathBuf::from(text));
    }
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
    let mut path = String::with_capacity(folder.len() + name.len() + 1);
    push_folder(&mut path, folder);
    path.push_str(name);
    path
}

/// The path of a name in a folder, also if the name is not UTF-8.
pub(super) fn within_os(folder: &str, name: &OsStr) -> String {
    let mut path = String::with_capacity(folder.len() + name.len() + 1);
    push_folder(&mut path, folder);
    push_text(&mut path, name);
    path
}

/// The folder and the separator after it, if one is needed before a name.
fn push_folder(path: &mut String, folder: &str) {
    path.push_str(folder);
    if !folder.is_empty() && !folder.ends_with('/') {
        path.push('/');
    }
}

/// Whether a name fits one of the patterns of `leave_out`. The function `path.matches` of the library
/// says the same.
pub(super) fn fits_one(name: &str, patterns: &[String]) -> bool {
    let mut characters: Option<Vec<char>> = None;
    for pattern in patterns {
        let is_pattern = pattern
            .bytes()
            .any(|byte| matches!(byte, b'*' | b'?' | b'['));
        if !is_pattern {
            let is_shown = pattern.starts_with('.') || !name.starts_with('.');
            if is_shown && name == pattern {
                return true;
            }
        } else {
            let name_characters = characters.get_or_insert_with(|| name.chars().collect());
            let pattern_characters: Vec<char> = pattern.chars().collect();
            if fits(name_characters, &pattern_characters) {
                return true;
            }
        }
    }
    false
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

    use super::{fits_one, path, text, within, within_os};

    // [PRG-53]
    #[test]
    fn names_are_joined_to_folders_and_compared_as_the_library_does() {
        assert_eq!(within("a", "b"), "a/b");
        assert_eq!(within("a/", "b"), "a/b");
        assert_eq!(within("", "b"), "b");
        assert_eq!(within_os("a", OsStr::from_bytes(b"r\xe9")), "a/r\0e9");
        assert!(!fits_one(".git", &[]));
        assert!(fits_one(".git", &[".git".to_owned()]));
        assert!(!fits_one("src", &[".git".to_owned()]));
        assert!(fits_one("a.tmp", &["*.tmp".to_owned(), ".git".to_owned()]));
        assert!(!fits_one(".a.tmp", &["*.tmp".to_owned()]));
        assert!(fits_one("a.tmp", &["*.tmp".to_owned(), "a.tmp".to_owned()]));
    }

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
