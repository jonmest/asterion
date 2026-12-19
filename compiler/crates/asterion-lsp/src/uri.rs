//! The addresses of files, as `file:///home/me/shop/src/main.ast`.

use std::fmt::Write;
use std::path::{Path, PathBuf};

/// The path of a `file:` address, or `None` for another kind of address.
pub(crate) fn to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // The host is empty, or `localhost`.
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let decoded = decode(rest)?;
    // `/c:/work` on Windows is `c:/work`.
    let bytes = decoded.as_bytes();
    let has_drive = matches!(bytes, [b'/', letter, b':', ..] if letter.is_ascii_alphabetic());
    let path = if has_drive {
        decoded.get(1..).unwrap_or_default().to_owned()
    } else {
        decoded
    };
    Some(PathBuf::from(path))
}

/// The `file:` address of a path.
pub(crate) fn from_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut uri = "file://".to_owned();
    if !text.starts_with('/') {
        uri.push('/');
    }
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            uri.push(char::from(byte));
        } else if byte == b':' && uri.len() == "file:///".len() + 1 {
            // The colon after the letter of a drive.
            uri.push(':');
        } else {
            write!(uri, "%{byte:02X}").ok();
        }
    }
    uri
}

/// Text with `%20` and the like replaced by their bytes. `None` if the bytes are not UTF-8.
fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        let escaped = match after {
            [high, low, ..] if byte == b'%' => hex(*high).zip(hex(*low)),
            _ => None,
        };
        if let (Some((high, low)), Some(remaining)) = (escaped, after.get(2..)) {
            bytes.push(high * 16 + low);
            rest = remaining;
        } else {
            bytes.push(byte);
            rest = after;
        }
    }
    String::from_utf8(bytes).ok()
}

fn hex(digit: u8) -> Option<u8> {
    char::from(digit)
        .to_digit(16)
        .and_then(|value| u8::try_from(value).ok())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{from_path, to_path};

    #[test]
    fn addresses_and_paths_are_the_same_both_ways() {
        let path = Path::new("/home/me/my shop/src/ä.ast");
        let uri = from_path(path);
        assert_eq!(uri, "file:///home/me/my%20shop/src/%C3%A4.ast");
        assert_eq!(to_path(&uri).unwrap(), path);
        assert_eq!(
            to_path("file:///c%3A/work/a.ast").unwrap(),
            Path::new("c:/work/a.ast")
        );
        assert_eq!(to_path("untitled:Untitled-1"), None);
        assert_eq!(to_path("file:///a%2").unwrap(), Path::new("/a%2"));
    }
}
