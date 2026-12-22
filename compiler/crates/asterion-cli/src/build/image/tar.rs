//! Tar files with nothing in them that differs from one build to the next: no times, no users, and
//! modes that do not come from the disk. The form is `ustar` of POSIX, with a `pax` header for what
//! does not fit into it.

use std::collections::BTreeSet;

/// The size of a header, and of the blocks that contents are filled up to.
const BLOCK: usize = 512;

/// The longest name that a header has room for.
const NAME: usize = 100;

/// The largest size that a header has room for: 11 octal digits.
const SIZE: usize = 0o777_7777_7777;

/// A file or a folder in a tar file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Item {
    /// Its path from the root, with `/` between the parts and none in front.
    pub(super) path: String,
    pub(super) kind: Kind,
}

/// What an [`Item`] is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Kind {
    Folder,
    File(Vec<u8>),
    /// A file that the system may run.
    Executable(Vec<u8>),
}

/// A tar file with these items, sorted by their paths, and with the folders that they are in.
pub(super) fn written(mut items: Vec<Item>) -> Vec<u8> {
    let mut folders = BTreeSet::new();
    for item in &items {
        let slashes = item.path.match_indices('/');
        folders.extend(slashes.filter_map(|(end, _)| item.path.get(..end)));
        if item.kind == Kind::Folder {
            folders.insert(&item.path);
        }
    }
    let folders = folders.into_iter().map(|path| Item {
        path: path.to_owned(),
        kind: Kind::Folder,
    });
    let folders: Vec<_> = folders.collect();
    items.retain(|item| item.kind != Kind::Folder);
    items.extend(folders);
    items.sort_by(|one, other| one.path.cmp(&other.path));
    items.dedup_by(|one, other| one.path == other.path);
    let mut tar = Vec::new();
    for item in &items {
        add(&mut tar, item);
    }
    // Two empty blocks are the end.
    tar.resize(tar.len() + 2 * BLOCK, 0);
    tar
}

fn add(tar: &mut Vec<u8>, item: &Item) {
    let (name, mode, flag, content): (_, _, _, &[u8]) = match &item.kind {
        Kind::Folder => (format!("{}/", item.path), "0000755", b'5', &[]),
        Kind::File(content) => (item.path.clone(), "0000644", b'0', content),
        Kind::Executable(content) => (item.path.clone(), "0000755", b'0', content),
    };
    let mut extra = String::new();
    if name.len() > NAME {
        extra.push_str(&record("path", &name));
    }
    if content.len() > SIZE {
        extra.push_str(&record("size", &content.len().to_string()));
    }
    if !extra.is_empty() {
        add_with_header(tar, "pax", "0000644", b'x', extra.as_bytes());
    }
    add_with_header(tar, &name, mode, flag, content);
}

/// A line of a `pax` header, which starts with its own length.
fn record(key: &str, value: &str) -> String {
    let rest = format!(" {key}={value}\n");
    let mut length = rest.len();
    loop {
        let line = format!("{length}{rest}");
        if line.len() == length {
            return line;
        }
        length = line.len();
    }
}

fn add_with_header(tar: &mut Vec<u8>, name: &str, mode: &str, flag: u8, content: &[u8]) {
    // The sum of a header is made with spaces in its own place.
    let unsummed = header(name, mode, flag, content.len(), "        ");
    let sum: u32 = unsummed.iter().map(|byte| u32::from(*byte)).sum();
    let sum = format!("{sum:06o}\0 ");
    tar.extend(header(name, mode, flag, content.len(), &sum));
    tar.extend(content);
    tar.resize(tar.len().next_multiple_of(BLOCK), 0);
}

fn header(name: &str, mode: &str, flag: u8, size: usize, sum: &str) -> Vec<u8> {
    let mut header: Vec<u8> = name.bytes().take(NAME).collect();
    header.resize(NAME, 0);
    // The mode, the user and the group, which are root, the size, and the time, which is the
    // start of 1970.
    let size = format!("{:011o}", size.min(SIZE));
    let numbers = [mode, "0000000", "0000000", &size, "00000000000", sum];
    header.extend(numbers.join("\0").bytes());
    header.push(flag);
    // No link.
    header.resize(header.len() + NAME, 0);
    header.extend(b"ustar\0");
    header.extend(b"00");
    header.resize(BLOCK, 0);
    header
}

#[cfg(test)]
mod tests {
    use super::{Item, Kind, record, written};

    fn item(path: &str, kind: Kind) -> Item {
        Item {
            path: path.to_owned(),
            kind,
        }
    }

    // [PKG-31]
    #[test]
    fn items_are_sorted_and_come_after_their_folders() {
        let tar = written(vec![
            item("b/c.txt", Kind::File(b"text".to_vec())),
            item("a", Kind::Executable(b"code".to_vec())),
            item("b", Kind::Folder),
        ]);
        assert_eq!(tar.len(), 512 * (2 + 1 + 2 + 2));
        let name = |block: usize| tar.get(block * 512..).unwrap();
        assert!(name(0).starts_with(b"a\0"));
        assert!(name(1).starts_with(b"code\0"));
        assert!(name(2).starts_with(b"b/\0"));
        assert!(name(3).starts_with(b"b/c.txt\0"));
        assert!(name(4).starts_with(b"text\0"));
        assert!(tar.get(5 * 512..).unwrap().iter().all(|byte| *byte == 0));
    }

    // [PKG-31]
    #[test]
    fn a_long_name_goes_into_a_line_that_counts_itself() {
        assert_eq!(record("path", "abc"), "12 path=abc\n");
        // The length gets a digit more by counting its own digits.
        let line = record("path", &"a".repeat(91));
        assert_eq!(line.len(), 101);
        assert!(line.starts_with("101 path=a"), "{line}");
    }
}
