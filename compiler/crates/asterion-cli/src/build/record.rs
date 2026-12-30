//! The file that says what went into a build, and what came out of it (PKG-19).

use std::fmt::Write as _;
use std::path::{Component, Path};

use asterion_compile::{Audited, Package};
use sha2::{Digest, Sha256};

use crate::packages::lock::{self, Entry};
use crate::program::{Compiled, Place};

/// The name of the file in `dist`.
pub(crate) const FILE: &str = "build.json";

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
    /// What the compiler writes: `js`, or the name of a machine.
    pub(crate) target: &'build str,
    /// The code besides the standard library that the compiler adds to the program: its JavaScript,
    /// or the start program for the machine.
    pub(crate) added: &'build [&'build [u8]],
    /// What `asterion.lock` says about the packages from Git.
    pub(crate) locked: &'build [Entry],
    /// The files of foreign code, which the build copies. Sorted.
    pub(crate) foreign: &'build [File],
    /// What else the build read: for an image, what it has besides the program (PKG-31).
    pub(crate) read: &'build [File],
    /// The image that the build wrote, as JSON.
    pub(crate) image: Option<&'build str>,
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

/// The hash of what the compiler itself adds to every program: its standard library and the code in
/// `added`. Two compilers with the same version can differ in them.
fn library(added: &[&[u8]]) -> String {
    let mut all = Sha256::new();
    for (module, text) in asterion_compile::library() {
        part(&mut all, module);
        part(&mut all, text);
    }
    for code in added {
        part(&mut all, code);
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
    /// The hash of everything that the build read: the compiler with its library, whose hash is
    /// `library`, the target, the source files, the files of foreign code, and what else an image has.
    fn input(&self, library: &str) -> String {
        let mut all = Sha256::new();
        part(&mut all, COMPILER);
        part(&mut all, self.target);
        part(&mut all, library);
        part(&mut all, &self.compiled.read);
        for file in self.foreign.iter().chain(self.read) {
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
        // The start program in it has some megabytes, so its hash is made once.
        let library = library(self.added);
        let mut record = String::from("{\n");
        let mut line = |key: &str, value: String| {
            let _infallible = writeln!(record, "  {}: {value},", text(key));
        };
        line("compiler", text(COMPILER));
        line("target", text(self.target));
        line("library", text(&library));
        line("name", optional(name));
        line("version", optional(version.as_deref()));
        line("effects", list(&compilation.effects));
        line("foreign", (!self.foreign.is_empty()).to_string());
        line("packages", block('[', &packages, ']'));
        line("input", text(&self.input(&library)));
        if let Some(image) = self.image {
            line("image", image.to_owned());
        }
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

/// A file that an earlier build says it wrote.
pub(crate) struct Earlier {
    /// Its path in the folder of the build, with `/` between the parts.
    pub(crate) name: String,
    /// The SHA-256 that the file had.
    pub(crate) sha256: String,
}

/// The files that the build with this file wrote. A name that does not stay inside the folder
/// is left out, because the file can come from anyone.
pub(crate) fn files_of(record: &str) -> Vec<Earlier> {
    let Some((_, output)) = record.split_once("\"output\": {") else {
        return Vec::new();
    };
    let lines = output.lines().map(str::trim);
    let lines = lines.take_while(|line| !line.starts_with('}'));
    let files = lines.filter_map(|line| {
        let (name, sha256) = line.strip_prefix('"')?.rsplit_once("\": \"")?;
        let sha256 = sha256.trim_end_matches(',').strip_suffix('"')?;
        Some((plain(name)?, sha256))
    });
    let is_inside = |name: &String| {
        let mut parts = Path::new(name).components();
        let is_plain = !name.is_empty() && !name.contains('\\');
        is_plain && parts.all(|part| matches!(part, Component::Normal(_)))
    };
    let files = files.filter(|(name, _)| is_inside(name));
    let files = files.map(|(name, sha256)| Earlier {
        name,
        sha256: sha256.to_owned(),
    });
    files.collect()
}

/// A name as it was before [`text`] wrote it. `None` if it has a character that no name of a
/// file of a build has.
fn plain(written: &str) -> Option<String> {
    let mut name = String::new();
    let mut characters = written.chars();
    while let Some(character) = characters.next() {
        if character == '\\' {
            name.push(characters.next().filter(|escaped| *escaped == '"')?);
        } else {
            name.push(character);
        }
    }
    Some(name)
}

/// Lines between brackets, each on its own line.
fn block(open: char, lines: &[String], close: char) -> String {
    if lines.is_empty() {
        format!("{open}{close}")
    } else {
        format!("{open}\n{}\n  {close}", lines.join(",\n"))
    }
}

pub(super) fn list(values: &[String]) -> String {
    let values: Vec<_> = values.iter().map(|value| text(value)).collect();
    format!("[{}]", values.join(", "))
}

pub(super) fn optional(value: Option<&str>) -> String {
    value.map_or_else(|| "null".to_owned(), text)
}

/// Text as JSON writes it.
pub(super) fn text(value: &str) -> String {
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
    use super::{block, files_of, list, optional, text};

    // [ARC-25]
    #[test]
    fn only_files_inside_the_folder_are_taken_from_an_earlier_build() {
        let record = "{\n  \"input\": \"1\",\n  \"output\": {\n    \"foreign/a.js\": \"2\",\n    \
                      \"../away.js\": \"3\",\n    \"/etc/passwd\": \"4\",\n    \"\": \"6\",\n    \
                      \"a\\\"b.js\": \"8\",\n    \"a\\\\b.js\": \"9\",\n    \
                      \"main.js\": \"5\"\n  },\n  \"after\": \"7\"\n}\n";
        let files = files_of(record);
        let files: Vec<_> = files
            .iter()
            .map(|file| (&*file.name, &*file.sha256))
            .collect();
        let kept = [("foreign/a.js", "2"), ("a\"b.js", "8"), ("main.js", "5")];
        assert_eq!(files, kept);
        assert!(files_of("{}").is_empty());
    }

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
