//! The file that says what went into a build, and what came out of it (PKG-19).

use std::fmt::Write as _;

use asterion_compile::{Audited, Package};
use sha2::{Digest, Sha256};

use crate::packages::lock::{self, Entry};
use crate::program::{Compiled, Place};

/// The name of the file in `dist`.
pub(crate) const FILE: &str = "build.json";

/// What the compiler writes.
const TARGET: &str = "js";

/// The version of the compiler.
const COMPILER: &str = env!("CARGO_PKG_VERSION");

/// A file of a build.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct File {
    /// Its name in `dist`, with `/` between the parts.
    pub(crate) name: String,
    pub(crate) content: Vec<u8>,
}

/// A build.
pub(crate) struct Build<'build> {
    pub(crate) compiled: &'build Compiled,
    /// What `asterion.lock` says about the packages from Git.
    pub(crate) locked: &'build [Entry],
    /// The files of foreign code, which the build copies. Sorted.
    pub(crate) foreign: &'build [File],
    /// The files that the compiler wrote. Sorted.
    pub(crate) made: &'build [File],
}

/// The hash of the source files of all packages, with the names that imports find them by.
pub(crate) fn sources(packages: &[Package]) -> String {
    let mut all = Sha256::new();
    for package in packages {
        part(&mut all, package.name.as_deref().unwrap_or_default());
        count(&mut all, package.dependencies.len());
        for dependency in &package.dependencies {
            part(&mut all, &dependency.name);
            count(&mut all, dependency.package);
        }
        count(&mut all, package.sources.len());
        for source in &package.sources {
            part(&mut all, &source.module);
            part(&mut all, &source.text);
        }
    }
    lock::hex(&all.finalize())
}

/// Adds text with its length, so that two texts in a row are never read as other two.
fn part(all: &mut Sha256, text: impl AsRef<[u8]>) {
    count(all, text.as_ref().len());
    all.update(text);
}

fn count(all: &mut Sha256, number: usize) {
    all.update(u64::try_from(number).unwrap_or(u64::MAX).to_le_bytes());
}

impl Build<'_> {
    /// The hash of everything that the build read: the compiler, the target, the source files, and
    /// the files of foreign code.
    fn input(&self) -> String {
        let mut all = Sha256::new();
        part(&mut all, COMPILER);
        part(&mut all, TARGET);
        part(&mut all, &self.compiled.read);
        for file in self.foreign {
            part(&mut all, &file.name);
            part(&mut all, &file.content);
        }
        lock::hex(&all.finalize())
    }

    /// The text of the file. It is the same for the same build on every machine.
    pub(crate) fn written(&self) -> String {
        let compilation = &self.compiled.compilation;
        let program = self.compiled.places.first();
        let name = program.and_then(|place| place.name.as_deref());
        let version = program.and_then(|place| place.version.as_ref());
        let version = version.map(ToString::to_string);
        let places = self.compiled.places.iter().skip(1);
        let packages: Vec<_> = places.map(|place| self.package(place)).collect();
        let files = self.foreign.iter().chain(self.made);
        let mut output: Vec<_> = files
            .map(|file| {
                let hash = lock::hash(&file.content);
                format!("    {}: {}", text(&file.name), text(&hash))
            })
            .collect();
        output.sort();
        let mut record = String::from("{\n");
        let mut line = |key: &str, value: String| {
            let _infallible = writeln!(record, "  {}: {value},", text(key));
        };
        line("compiler", text(COMPILER));
        line("target", text(TARGET));
        line("name", optional(name));
        line("version", optional(version.as_deref()));
        line("effects", list(&compilation.effects));
        line("foreign", (!self.foreign.is_empty()).to_string());
        line("packages", block('[', &packages, ']'));
        line("input", text(&self.input()));
        let _infallible = writeln!(record, "  \"output\": {}\n}}", block('{', &output, '}'));
        record
    }

    /// What the file says about a dependency.
    fn package(&self, place: &Place) -> String {
        let name = place.name.as_deref().unwrap_or_default();
        let audited = self.compiled.compilation.audit.iter();
        let audited = audited.into_iter().find(|package| package.name == name);
        let nothing = Audited {
            name: String::new(),
            effects: Vec::new(),
            has_foreign_code: false,
        };
        let audited = audited.unwrap_or(&nothing);
        let version = place.version.as_ref().map(ToString::to_string);
        let for_tests = self
            .compiled
            .only_for_tests
            .iter()
            .any(|other| other == name);
        let mut fields = vec![
            ("name", text(name)),
            ("version", optional(version.as_deref())),
            ("effects", list(&audited.effects)),
            ("foreign", audited.has_foreign_code.to_string()),
            ("for_tests", for_tests.to_string()),
        ];
        if let Some(entry) = self.locked.iter().find(|entry| entry.name == name) {
            fields.push(("git", text(&entry.commit.url)));
            fields.push(("commit", text(&entry.commit.id)));
            fields.push(("sha256", text(&entry.sha256)));
        }
        let fields = fields.iter();
        let fields: Vec<_> = fields
            .map(|(key, value)| format!("{}: {value}", text(key)))
            .collect();
        format!("    {{ {} }}", fields.join(", "))
    }
}

/// Lines between brackets, each on its own line.
fn block(open: char, lines: &[String], close: char) -> String {
    if lines.is_empty() {
        format!("{open}{close}")
    } else {
        format!("{open}\n{}\n  {close}", lines.join(",\n"))
    }
}

fn list(values: &[String]) -> String {
    let values: Vec<_> = values.iter().map(|value| text(value)).collect();
    format!("[{}]", values.join(", "))
}

fn optional(value: Option<&str>) -> String {
    value.map_or_else(|| "null".to_owned(), text)
}

/// Text as JSON writes it.
fn text(value: &str) -> String {
    let mut written = String::from('"');
    for character in value.chars() {
        match character {
            '"' => written.push_str("\\\""),
            '\\' => written.push_str("\\\\"),
            control if control < ' ' => {
                let _infallible = write!(written, "\\u{:04x}", u32::from(control));
            }
            other => written.push(other),
        }
    }
    written.push('"');
    written
}

#[cfg(test)]
mod tests {
    use super::{block, list, optional, text};

    // [PKG-19]
    #[test]
    fn text_is_written_as_json() {
        assert_eq!(text("a \"b\" \\ \n"), "\"a \\\"b\\\" \\\\ \\u000a\"");
        assert_eq!(
            list(&["Console".to_owned(), "Net".to_owned()]),
            "[\"Console\", \"Net\"]"
        );
        assert_eq!(list(&[]), "[]");
        assert_eq!(optional(None), "null");
        assert_eq!(block('[', &[], ']'), "[]");
    }
}
