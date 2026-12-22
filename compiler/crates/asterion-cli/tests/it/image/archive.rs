//! Reads an image back: its tar files, and the contents that its JSON names by their SHA-256.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::files::folder;

/// A file or a folder in a tar file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) mode: String,
    pub(crate) content: Vec<u8>,
}

/// The entries of a tar file by their names. Checks what is the same in every one of them, and
/// that they are sorted.
pub(crate) fn entries(tar: &[u8]) -> BTreeMap<String, Entry> {
    let mut entries = BTreeMap::new();
    let mut rest = tar;
    let mut long = None;
    let mut last = String::new();
    while rest[0] != 0 {
        let (header, after) = rest.split_at(512);
        let text = |from: usize, to: usize| {
            let field = &header[from..to];
            let end = field.iter().position(|byte| *byte == 0);
            String::from_utf8(field[..end.unwrap_or(field.len())].to_vec()).unwrap()
        };
        let number = |from, to| usize::from_str_radix(text(from, to).trim(), 8).unwrap();
        assert_eq!((number(108, 116), number(116, 124)), (0, 0), "root owns it");
        assert_eq!(number(136, 148), 0, "the time is fixed");
        let sum = |(place, byte): (usize, &u8)| {
            let is_sum = (148..156).contains(&place);
            usize::from(if is_sum { b' ' } else { *byte })
        };
        let sum: usize = header.iter().enumerate().map(sum).sum();
        assert_eq!(number(148, 156), sum);
        let size = number(124, 136);
        let content = after[..size].to_vec();
        rest = &after[size.next_multiple_of(512)..];
        if header[156] == b'x' {
            let record = String::from_utf8(content).unwrap();
            let (_, path) = record.split_once(" path=").unwrap();
            long = Some(path.trim_end().to_owned());
            continue;
        }
        let name = long.take().unwrap_or_else(|| text(0, 100));
        assert!(last < name, "{last} comes before {name}");
        last.clone_from(&name);
        let mode = text(100, 108);
        entries.insert(name, Entry { mode, content });
    }
    assert!(rest.iter().all(|byte| *byte == 0));
    entries
}

/// An image layout.
pub(crate) struct Layout {
    pub(crate) files: BTreeMap<String, Entry>,
}

impl Layout {
    /// Reads the tar file at `path`, and compares every content with the SHA-256 that it is named
    /// after.
    pub(crate) fn read(path: &Path) -> Self {
        let files = entries(&folder::read(path));
        for (name, entry) in &files {
            if let Some(name) = name.strip_prefix("blobs/sha256/")
                && !name.is_empty()
            {
                assert_eq!(name, sha256(&entry.content));
            }
        }
        Self { files }
    }

    /// The text of a file.
    pub(crate) fn text(&self, name: &str) -> String {
        String::from_utf8(self.files[name].content.clone()).unwrap()
    }

    /// The content with a digest such as `sha256:1f...`.
    fn blob(&self, digest: &str) -> &[u8] {
        let sha256 = digest.strip_prefix("sha256:").unwrap();
        &self.files[&format!("blobs/sha256/{sha256}")].content
    }

    /// The JSON with a digest.
    pub(crate) fn json(&self, digest: &str) -> String {
        String::from_utf8(self.blob(digest).to_vec()).unwrap()
    }

    /// The description of how the image of this manifest starts, and the files of all its layers.
    pub(crate) fn image(&self, manifest: &str) -> (String, BTreeMap<String, Entry>) {
        let digests = digests(&self.json(manifest));
        let (config, layers) = digests.split_first().unwrap();
        let config = self.json(config);
        for layer in layers {
            assert!(config.contains(layer), "{config} has no {layer}");
        }
        let layers = layers.iter().map(|layer| entries(self.blob(layer)));
        (config, layers.flatten().collect())
    }
}

/// The digests that references in this JSON have, in their order.
pub(crate) fn digests(json: &str) -> Vec<String> {
    let parts = json.split("\"digest\":\"").skip(1);
    parts
        .map(|part| part.split('"').next().unwrap().to_owned())
        .collect()
}

pub(crate) fn sha256(content: &[u8]) -> String {
    let mut text = String::new();
    for byte in Sha256::digest(content) {
        write!(text, "{byte:02x}").unwrap();
    }
    text
}
