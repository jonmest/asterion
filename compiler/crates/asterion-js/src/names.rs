//! Names that do not collide in JavaScript.

use asterion_span::UnorderedMap;

/// Names that JavaScript does not allow for variables, or that the generated code needs itself.
const RESERVED: [&str; 49] = [
    "arguments",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "eval",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "undefined",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

/// The names in one part of the program.
#[derive(Debug, Default)]
pub(crate) struct Names {
    /// How often each name was asked for.
    counts: UnorderedMap<String, usize>,
}

impl Names {
    /// A name that looks like `name` and was not given out before. Names in Asterion never contain
    /// `$`, so a number after it cannot collide with one of them.
    pub(crate) fn unique(&mut self, name: &str) -> String {
        let earlier = self.counts.get(name).copied().unwrap_or(0);
        self.counts.insert(name.to_owned(), earlier + 1);
        if earlier == 0 && !RESERVED.contains(&name) {
            name.to_owned()
        } else {
            format!("{name}${}", earlier + 1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Names;

    #[test]
    fn names_are_unique() {
        let mut names = Names::default();
        let given = ["x", "x", "new", "new", "x"].map(|name| names.unique(name));
        assert_eq!(given, ["x", "x$2", "new$1", "new$2", "x$3"]);
    }
}
