//! Adding a new package to the `packages` list of its workspace (PKG-04, PKG-20).

use std::io;
use std::path::{Component, Path, PathBuf};

use crate::disk;
use crate::packages::manifest::FILE;

/// Adds the new package at `folder` to the nearest workspace above it (PKG-04).
pub(crate) fn add(folder: &Path) -> io::Result<()> {
    let Some(root) = workspace_above(folder) else {
        return Ok(());
    };
    let full = disk::full_path(folder)?;
    let Some(relative) = relative_path(&root, &full) else {
        return Ok(());
    };
    let file = root.join(FILE);
    let Ok(text) = String::from_utf8(disk::read(&file)?) else {
        return Ok(());
    };
    let Ok(table) = text.parse::<toml::Table>() else {
        return Ok(());
    };
    let packages = table
        .get("workspace")
        .and_then(|workspace| workspace.get("packages"))
        .and_then(|packages| packages.as_array());
    let Some(packages) = packages else {
        return Ok(());
    };
    if packages
        .iter()
        .any(|value| value.as_str() == Some(relative.as_str()))
    {
        return Ok(());
    }
    match add_package(&text, &relative, packages) {
        Some(edited) => disk::replace(&file, &edited),
        None => Ok(()),
    }
}

/// The nearest folder above `folder` with an `asterion.toml` that has `[workspace]`.
fn workspace_above(folder: &Path) -> Option<PathBuf> {
    let full = disk::full_path(folder).ok()?;
    for ancestor in full.ancestors().skip(1) {
        let file = ancestor.join(FILE);
        if !disk::is_file(&file) {
            continue;
        }
        let Ok(bytes) = disk::read(&file) else {
            continue;
        };
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        let Ok(table) = text.parse::<toml::Table>() else {
            continue;
        };
        if table.contains_key("workspace") {
            return Some(ancestor.to_owned());
        }
    }
    None
}

/// The path of `folder` from `root`, with `/` between folders.
fn relative_path(root: &Path, folder: &Path) -> Option<String> {
    let rest = folder.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for part in rest.components() {
        match part {
            Component::Normal(name) => parts.push(name.to_str()?.to_owned()),
            Component::Prefix(_)
            | Component::RootDir
            | Component::CurDir
            | Component::ParentDir => return None,
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

/// Adds `path` to the `packages` list in `text`, keeping its formatting and comments.
fn add_package(text: &str, path: &str, entries: &[toml::Value]) -> Option<String> {
    let (open, close) = packages_array(text)?;
    let has_entries = !entries.is_empty();
    let inner = text.get(open + 1..close)?;
    let quoted = toml_string(path);
    let prefix = text.get(..close)?;
    let line_start = prefix.rfind('\n').map_or(0, |at| at + 1);
    let own_line = text.get(line_start..close)?.trim().is_empty();
    if !own_line || !inner.contains('\n') {
        let trimmed = inner.trim_end();
        let added = if !has_entries {
            quoted
        } else if trimmed.ends_with(',') {
            format!(" {quoted}")
        } else {
            format!(", {quoted}")
        };
        let at = if has_entries {
            open + 1 + trimmed.len()
        } else {
            open + 1
        };
        let mut edited = text.to_owned();
        edited.insert_str(at, &added);
        return Some(edited);
    }
    let last = last_code_end(inner);
    let trailing_comma = last.is_some_and(|(_, character)| character == ',');
    let indent = if let Some(indent) = first_indent(inner) {
        indent
    } else {
        let mut base = text.get(line_start..close)?.to_owned();
        base.push_str("  ");
        base
    };
    let mut edited = text.to_owned();
    let mut shift = 0;
    if let Some((end, character)) = last
        && character != ','
    {
        edited.insert(open + 1 + end, ',');
        shift = 1;
    }
    let comma = if trailing_comma { "," } else { "" };
    let entry = format!("{indent}{quoted}{comma}\n");
    edited.insert_str(line_start + shift, &entry);
    Some(edited)
}

/// Where the `[...]` value of `packages` in `[workspace]` starts and ends.
fn packages_array(text: &str) -> Option<(usize, usize)> {
    let mut in_workspace = false;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let code = code_before_comment(line).trim();
        if code.starts_with('[') && code.ends_with(']') {
            in_workspace = code == "[workspace]";
            at += line.len();
            continue;
        }
        if in_workspace
            && let Some(rest) = code.strip_prefix("packages")
            && rest.trim_start().starts_with('=')
        {
            let eq = line.find('=')?;
            let open = first_array_open(text, at + eq + 1)?;
            let close = array_close(text, open)?;
            return Some((open, close));
        }
        at += line.len();
    }
    None
}

/// The first non-space character after `start`, if it is `[`, and where it is.
fn first_array_open(text: &str, start: usize) -> Option<usize> {
    let tail = text.get(start..)?;
    for (offset, character) in tail.char_indices() {
        if character.is_whitespace() {
            continue;
        }
        return (character == '[').then_some(start + offset);
    }
    None
}

/// The matching `]` of the array that opens at `open`.
fn array_close(text: &str, open: usize) -> Option<usize> {
    let tail = text.get(open + 1..)?;
    let mut basic = false;
    let mut literal = false;
    let mut escape = false;
    let mut comment = false;
    let mut nested = 0;
    for (at, character) in tail.char_indices() {
        if comment {
            if character == '\n' {
                comment = false;
            }
            continue;
        }
        if basic {
            if escape {
                escape = false;
            } else if character == '\\' {
                escape = true;
            } else if character == '"' {
                basic = false;
            }
            continue;
        }
        if literal {
            if character == '\'' {
                literal = false;
            }
            continue;
        }
        match character {
            '"' => basic = true,
            '\'' => literal = true,
            '#' => comment = true,
            '[' => nested += 1,
            ']' if nested == 0 => return Some(open + 1 + at),
            ']' => nested -= 1,
            _ => {}
        }
    }
    None
}

/// The text of `line` before a `#` comment outside of strings.
fn code_before_comment(line: &str) -> &str {
    let mut quote = None;
    let mut escape = false;
    for (at, character) in line.char_indices() {
        if let Some(open) = quote {
            if open == '"' {
                if escape {
                    escape = false;
                } else if character == '\\' {
                    escape = true;
                } else if character == '"' {
                    quote = None;
                }
            } else if character == '\'' {
                quote = None;
            }
        } else if character == '"' || character == '\'' {
            quote = Some(character);
        } else if character == '#' {
            return line.get(..at).unwrap_or(line);
        }
    }
    line
}

/// Where the last entry line of a list ends, and its last character.
fn last_code_end(inner: &str) -> Option<(usize, char)> {
    let mut found = None;
    let mut at = 0;
    for line in inner.split_inclusive('\n') {
        let trimmed = code_before_comment(line).trim_end();
        if let Some(last) = trimmed.chars().next_back() {
            found = Some((at + trimmed.len(), last));
        }
        at += line.len();
    }
    found
}

/// The spaces or tabs before the first entry of a list.
fn first_indent(inner: &str) -> Option<String> {
    for line in inner.split_inclusive('\n') {
        if code_before_comment(line).trim().is_empty() {
            continue;
        }
        let length = line.len() - line.trim_start().len();
        return line.get(..length).map(str::to_owned);
    }
    None
}

/// `text` as a TOML basic string, with quotes around it.
fn toml_string(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            character if character.is_control() => {
                let code = u32::from(character);
                out.push_str("\\u00");
                if let Some(high) = char::from_digit((code >> 4) & 0xF, 16) {
                    out.push(high);
                }
                if let Some(low) = char::from_digit(code & 0xF, 16) {
                    out.push(low);
                }
            }
            character => out.push(character),
        }
    }
    out.push('"');
    out
}
