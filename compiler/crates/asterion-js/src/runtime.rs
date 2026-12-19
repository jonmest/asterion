//! The runtime: what programs need while they run. It is one file, `runtime.js`, in parts, and a
//! program gets only the parts that it uses (PKG-23).
//!
//! A line `// part: <name> needs: <other>, <other>` starts a part. A part gives the names of `$`
//! that a block `Object.assign(exported, {` lists, one on each line, and the handlers of system
//! effects that a block `Object.assign(system, {` lists. The compiled program uses the runtime only
//! as `$.name`, so the names that it mentions say which parts it needs. A test checks that `needs`
//! names every part whose names a part uses, so the closure over `needs` is all a program needs.

const RUNTIME: &str = include_str!("runtime.js");

/// The parts that every program gets.
const ALWAYS: [&str; 2] = ["core", "end"];

/// What starts a part.
const PART: &str = "// part: ";

/// The objects that parts add names to, and how the program reaches them from `$`.
const OBJECTS: [(&str, &str); 3] = [
    ("exported", ""),
    ("system", "system."),
    ("systemWaiting", "systemWaiting."),
];

/// The whole runtime, with all parts and comments.
#[must_use]
pub fn runtime() -> &'static str {
    RUNTIME
}

/// A part of the runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part<'runtime> {
    /// The name after `// part:`.
    pub name: &'runtime str,
    /// The parts whose names it uses.
    pub needs: Vec<&'runtime str>,
    /// Its lines, from the line that starts it up to the next part.
    pub text: &'runtime str,
    /// The names of `$` that it gives: `name` for `$.name`, and `system.Console` for
    /// `$.system.Console`.
    pub gives: Vec<String>,
    /// Whether it also gives names that its lines do not list, as `...readings` does.
    pub gives_more: GivesMore,
}

/// Whether a part gives names that its lines do not list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GivesMore {
    /// It gives only the names that it lists.
    No,
    /// It can give others.
    Yes,
}

/// The runtime, read as parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts<'runtime> {
    /// What comes before the first part.
    pub head: &'runtime str,
    /// The parts, in the order of the file.
    pub parts: Vec<Part<'runtime>>,
}

/// What is wrong with the parts of a runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartError {
    /// No line starts a part.
    NoParts,
    /// Two parts have the same name.
    Twice(String),
    /// A part needs one that does not exist.
    UnknownNeed {
        /// The part that needs it.
        part: String,
        /// The name of the part that does not exist.
        need: String,
    },
    /// A part that every program gets does not exist.
    Missing(String),
}

impl<'runtime> Parts<'runtime> {
    /// Reads the parts of `runtime`.
    ///
    /// # Errors
    /// If the parts do not fit together.
    pub fn new(runtime: &'runtime str) -> Result<Self, PartError> {
        let starts = part_starts(runtime);
        let Some(first) = starts.first() else {
            return Err(PartError::NoParts);
        };
        let head = runtime.get(..*first).unwrap_or_default();
        let ends = starts.iter().skip(1).copied().chain([runtime.len()]);
        let mut parts: Vec<Part<'runtime>> = Vec::new();
        for (start, end) in starts.iter().copied().zip(ends) {
            let part = part(runtime.get(start..end).unwrap_or_default());
            if parts.iter().any(|other| other.name == part.name) {
                return Err(PartError::Twice(part.name.to_owned()));
            }
            parts.push(part);
        }
        let all = Self { head, parts };
        all.check()?;
        Ok(all)
    }

    /// Whether every part that is named exists.
    fn check(&self) -> Result<(), PartError> {
        for name in ALWAYS {
            if self.find(name).is_none() {
                return Err(PartError::Missing(name.to_owned()));
            }
        }
        for part in &self.parts {
            for need in &part.needs {
                if self.find(need).is_none() {
                    return Err(PartError::UnknownNeed {
                        part: part.name.to_owned(),
                        need: (*need).to_owned(),
                    });
                }
            }
        }
        Ok(())
    }

    fn find(&self, name: &str) -> Option<&Part<'runtime>> {
        self.parts.iter().find(|part| part.name == name)
    }

    /// The names of the parts that `code` uses, with the parts that they need, in the order of the
    /// runtime.
    #[must_use]
    pub fn used(&self, code: &str) -> Vec<&'runtime str> {
        let mut wanted: Vec<&str> = ALWAYS.to_vec();
        for name in mentioned(code) {
            wanted.extend(self.giving(&name));
        }
        // Each part comes in once, so parts that need each other end the search too.
        let mut index = 0;
        while let Some(name) = wanted.get(index) {
            let needs = self.find(name).map(|part| part.needs.clone());
            for need in needs.unwrap_or_default() {
                if !wanted.contains(&need) {
                    wanted.push(need);
                }
            }
            index += 1;
        }
        let parts = self.parts.iter().map(|part| part.name);
        parts.filter(|name| wanted.contains(name)).collect()
    }

    /// The parts that give a name. A name that no part lists can come from one that gives more.
    fn giving(&self, name: &Name) -> Vec<&'runtime str> {
        let mut found = self.listing(&name.first);
        let mut unknown = found.is_empty();
        if let Some(second) = &name.second {
            let prefix = format!("{}.", name.first);
            let mut given = self.parts.iter().flat_map(|part| &part.gives);
            if given.any(|given| given.starts_with(&prefix)) {
                let inner = self.listing(&format!("{prefix}{second}"));
                unknown |= inner.is_empty();
                found.extend(inner);
            }
        }
        if unknown {
            let more = self.parts.iter();
            let more = more.filter(|part| part.gives_more == GivesMore::Yes);
            found.extend(more.map(|part| part.name));
        }
        found
    }

    /// The parts that list a name.
    fn listing(&self, key: &str) -> Vec<&'runtime str> {
        let parts = self.parts.iter().filter(|part| part.gives_name(key));
        parts.map(|part| part.name).collect()
    }

    /// The runtime with only the parts that `code` uses, and without the comments that fill a
    /// line, except the line that starts each part.
    #[must_use]
    pub fn for_code(&self, code: &str) -> String {
        let used = self.used(code);
        let mut text = String::new();
        let mut lines = self.head.lines();
        // The first line says what the runtime is.
        if let Some(first) = lines.next() {
            text.push_str(first);
            text.push('\n');
        }
        let used_parts = self.parts.iter().filter(|part| used.contains(&part.name));
        let parts = used_parts.flat_map(|part| part.text.lines());
        for line in lines.chain(parts) {
            let words = line.trim_start();
            if !words.starts_with("//") || words.starts_with(PART) {
                text.push_str(line);
                text.push('\n');
            }
        }
        text
    }
}

impl Part<'_> {
    fn gives_name(&self, key: &str) -> bool {
        self.gives.iter().any(|given| given == key)
    }
}

/// The runtime that `code` needs. The whole runtime if its parts do not fit together, which a test
/// rules out.
pub(crate) fn for_code(code: &str) -> String {
    Parts::new(RUNTIME).map_or_else(|_| RUNTIME.to_owned(), |parts| parts.for_code(code))
}

/// Where the lines that start parts are in `runtime`.
fn part_starts(runtime: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut at = 0;
    for line in runtime.split_inclusive('\n') {
        if line.trim_start().starts_with(PART) {
            starts.push(at);
        }
        at += line.len();
    }
    starts
}

/// A part, from its text.
fn part(text: &str) -> Part<'_> {
    let mut lines = text.lines();
    let first = lines.next().unwrap_or_default().trim_start();
    let first = first.strip_prefix(PART).unwrap_or(first);
    let (name, needs) = first.split_once(" needs: ").unwrap_or((first, ""));
    let needs = needs.split(',').map(str::trim);
    let (gives, gives_more) = gives(lines);
    Part {
        name: name.trim(),
        needs: needs.filter(|need| !need.is_empty()).collect(),
        text,
        gives,
        gives_more,
    }
}

/// The names that the blocks `Object.assign(<object>, {` of a part list, one at the start of each
/// line that is indented by four spaces. Another such line could give a name in another way, so a
/// part with one counts as giving more.
fn gives<'runtime>(lines: impl Iterator<Item = &'runtime str>) -> (Vec<String>, GivesMore) {
    let mut gives = Vec::new();
    let mut more = GivesMore::No;
    let mut object = None;
    for line in lines {
        if line == "  });" {
            object = None;
            continue;
        }
        let opened = OBJECTS.iter().find(|(name, _)| {
            let start = line.strip_prefix("  Object.assign(");
            start.and_then(|rest| rest.strip_prefix(name)) == Some(", {")
        });
        if let Some((_, prefix)) = opened {
            object = Some(*prefix);
            continue;
        }
        let Some(prefix) = object else {
            continue;
        };
        match given(line) {
            Given::Name(name) => gives.push(format!("{prefix}{name}")),
            Given::Other => more = GivesMore::Yes,
            Given::Nothing => {}
        }
    }
    (gives, more)
}

/// What a line in a block `Object.assign(<object>, {` gives.
enum Given<'line> {
    Name(&'line str),
    /// Names that the line does not show.
    Other,
    Nothing,
}

fn given(line: &str) -> Given<'_> {
    let Some(rest) = line.strip_prefix("    ") else {
        return Given::Nothing;
    };
    if rest.is_empty() || rest.starts_with([' ', '}', ')', ']']) || rest.starts_with("//") {
        return Given::Nothing;
    }
    let end = rest.find(|character: char| !is_name_character(character));
    let (name, after) = rest.split_at(end.unwrap_or(rest.len()));
    let is_name = name.starts_with(|character: char| !character.is_ascii_digit());
    if is_name && (after.starts_with([',', ':', '(']) || after.is_empty()) {
        Given::Name(name)
    } else {
        Given::Other
    }
}

fn is_name_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_' || character == '$'
}

/// A name that code reaches through `$`: `$.first`, or `$.first.second`.
#[derive(Debug, PartialEq, Eq)]
struct Name {
    first: String,
    second: Option<String>,
}

/// The names that `code` reaches through `$`. Text in strings counts as well, which can only add a
/// part that is not needed.
fn mentioned(code: &str) -> Vec<Name> {
    let mut names = Vec::new();
    for (at, _) in code.match_indices("$.") {
        let previous = code.get(..at).and_then(|text| text.chars().next_back());
        if previous.is_some_and(is_name_character) {
            continue;
        }
        let after = code.get(at + 2..).unwrap_or_default();
        let first = name_at(after);
        let second = after
            .get(first.len()..)
            .and_then(|text| text.strip_prefix('.'));
        let second = second.map(name_at).filter(|name| !name.is_empty());
        if !first.is_empty() {
            names.push(Name {
                first: first.to_owned(),
                second: second.map(str::to_owned),
            });
        }
    }
    names
}

/// The name at the start of `text`.
fn name_at(text: &str) -> &str {
    let end = text.find(|character: char| !is_name_character(character));
    text.get(..end.unwrap_or(text.len())).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{GivesMore, Name, Parts, mentioned, runtime};

    fn name(first: &str, second: Option<&str>) -> Name {
        Name {
            first: first.to_owned(),
            second: second.map(str::to_owned),
        }
    }

    // [PKG-23]
    #[test]
    fn names_through_dollar_are_found() {
        let code = "$.i32(1) + $$loop1.next; a$.b; $.system.Console; f($.list); $.";
        let found = mentioned(code);
        let expected = [
            name("i32", None),
            name("system", Some("Console")),
            name("list", None),
        ];
        assert_eq!(found, expected);
    }

    // [PKG-23]
    #[test]
    fn the_runtime_has_parts_that_fit_together() {
        let parts = Parts::new(runtime()).unwrap();
        let names: Vec<_> = parts.parts.iter().map(|part| part.name).collect();
        assert_eq!(names.first(), Some(&"core"));
        assert_eq!(names.last(), Some(&"end"));
        let more = parts
            .parts
            .iter()
            .filter(|part| part.gives_more == GivesMore::Yes);
        let more: Vec<_> = more.map(|part| part.name).collect();
        assert_eq!(more, ["numbers"]);
    }

    // [PKG-23]
    #[test]
    fn a_name_that_no_part_lists_takes_the_parts_that_give_more() {
        let parts = Parts::new(runtime()).unwrap();
        assert_eq!(parts.used(""), ["core", "end"]);
        assert_eq!(
            parts.used("$.convert_i32_to_f64(x)"),
            ["core", "numbers", "end"]
        );
        assert_eq!(
            parts.used("$.system.Files"),
            ["core", "text", "files", "end"]
        );
        assert_eq!(
            parts.used("$.foreign.i32"),
            ["core", "numbers", "foreign", "end"]
        );
    }

    // [PKG-23]
    #[test]
    fn parts_that_need_each_other_are_found_once() {
        let runtime =
            "const $ = (() => {\n  // part: core needs: end\n  // part: end needs: core\n})();\n";
        let parts = Parts::new(runtime).unwrap();
        assert_eq!(parts.used(""), ["core", "end"]);
    }
}
