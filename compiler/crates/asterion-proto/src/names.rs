//! What the types, fields, and functions of a `.proto` file are called in the program.

use std::collections::{BTreeMap, BTreeSet};

use crate::files;
use crate::read::tree::{Enum, EnumValue, File, Message};

/// The words of the language, which cannot be names.
const KEYWORDS: [&str; 39] = [
    "break", "continue", "defer", "deriving", "does", "effect", "else", "extern", "false", "fn",
    "for", "handle", "if", "impl", "import", "in", "kept", "let", "local", "match", "module",
    "mut", "once", "opaque", "pub", "resume", "return", "self", "test", "trait", "true", "try",
    "type", "unboxed", "unique", "while", "with", "Self", "_",
];

/// The types and variants that every module has, and those that the made code uses.
const TAKEN: [&str; 27] = [
    "Array", "Async", "Bool", "Channel", "Char", "Console", "Debug", "Display", "Eq", "Err",
    "Fail", "List", "Map", "Never", "None", "Ok", "Option", "Ord", "Range", "Result", "Self",
    "Set", "Some", "String", "Unit", "Json", "ExitCode",
];

/// A name that is not a word of the language: with `_` after it if it would be one.
fn allowed(name: String) -> String {
    let is_taken = KEYWORDS.contains(&name.as_str()) || TAKEN.contains(&name.as_str());
    if is_taken { format!("{name}_") } else { name }
}

/// The words of a name, which `_` or capital letters separate.
fn words(name: &str) -> Vec<String> {
    let letters: Vec<char> = name.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    for (place, letter) in letters.iter().enumerate() {
        let before = place.checked_sub(1).and_then(|place| letters.get(place));
        let after = letters.get(place + 1);
        let is_start = letter.is_ascii_uppercase()
            && before.is_some_and(|before| {
                !before.is_ascii_uppercase() || after.is_some_and(char::is_ascii_lowercase)
            });
        if !letter.is_ascii_alphanumeric() || is_start {
            words.push(word);
            word = String::new();
        }
        if letter.is_ascii_alphanumeric() {
            word.push(letter.to_ascii_lowercase());
        }
    }
    words.push(word);
    words.retain(|word| !word.is_empty());
    words
}

/// A name such as `unit_price`, for fields, operations, and functions.
pub(crate) fn snake(name: &str) -> String {
    let made = words(name).join("_");
    if made.starts_with(|first: char| first.is_ascii_digit()) || made.is_empty() {
        format!("_{made}")
    } else {
        allowed(made)
    }
}

/// A word with a capital letter at its start, and with `rest` of the other letters.
fn capital(word: &str, rest: fn(&char) -> char) -> String {
    let mut letters = word.chars();
    let first = letters.next().map(|first| first.to_ascii_uppercase());
    let rest = letters.map(|letter| rest(&letter));
    first.into_iter().chain(rest).collect()
}

/// A name such as `UnitPrice` for a type. Capital letters stay, as in `HTTPServer`.
pub(crate) fn of_type(name: &str) -> String {
    let made: String = name
        .split('_')
        .map(|word| capital(word, char::clone))
        .collect();
    upper(made)
}

/// A name such as `OrderPaid` for a variant, also from `ORDER_PAID`.
pub(crate) fn of_variant(name: &str) -> String {
    let is_loud = !name.contains(|letter: char| letter.is_ascii_lowercase());
    let rest = if is_loud {
        char::to_ascii_lowercase
    } else {
        char::clone
    };
    upper(name.split('_').map(|word| capital(word, rest)).collect())
}

/// The name, with a letter before it if it starts with something else.
fn upper(name: String) -> String {
    if name.starts_with(|first: char| first.is_ascii_uppercase()) {
        allowed(name)
    } else {
        format!("N{name}")
    }
}

/// A name that none of `used` is, with as many `_` at its end as that needs.
fn new_name(mut name: String, used: &mut BTreeSet<String>) -> String {
    while !used.insert(name.clone()) {
        name.push('_');
    }
    name
}

/// New names for names, in the same order, none of them twice, and none of them one of `used`.
pub(crate) fn different(
    names: impl Iterator<Item = String>,
    used: impl IntoIterator<Item = String>,
) -> Vec<String> {
    let mut used: BTreeSet<String> = used.into_iter().collect();
    names.map(|name| new_name(name, &mut used)).collect()
}

/// The names of the variants of an `enum`, without the name of the `enum` before them, which
/// `.proto` files repeat in each.
pub(crate) fn variants(found: &Enum, values: &[&EnumValue]) -> Vec<String> {
    let start = format!("{}_", words(&found.name).join("_"));
    let names = values.iter().map(|value| {
        let whole = value.name.to_ascii_lowercase();
        match whole.strip_prefix(&start) {
            Some(rest) if rest.starts_with(|first: char| first.is_ascii_alphabetic()) => {
                of_variant(rest)
            }
            _ => of_variant(&value.name),
        }
    });
    different(names, ["Other".to_owned()])
}

/// What the types of the files of one module are called.
#[derive(Debug, Default)]
pub(crate) struct Types {
    /// The names of messages and `enum`s, by their whole names in the `.proto` files.
    types: BTreeMap<String, String>,
    used: BTreeSet<String>,
}

impl Types {
    /// Names for the types of these files.
    pub(crate) fn of<'file>(files: impl Iterator<Item = &'file File>) -> Types {
        let mut made = Types::default();
        for file in files {
            made.inside(&file.package, "", &file.messages, &file.enums);
        }
        made
    }

    fn inside(&mut self, outer: &str, start: &str, messages: &[Message], enums: &[Enum]) {
        let of_messages = messages.iter().filter(|message| !message.is_entry);
        let names = of_messages.map(|message| &message.name);
        let names = names.chain(enums.iter().map(|found| &found.name));
        for name in names {
            let made = self.another(of_type(&format!("{start}_{name}")));
            self.types.insert(files::within(outer, name), made);
        }
        for message in messages {
            let start = format!("{start}_{}", message.name);
            let outer = files::within(outer, &message.name);
            self.inside(&outer, &start, &message.messages, &message.enums);
        }
    }

    /// A name that no type has yet, and this one has from now on.
    pub(crate) fn another(&mut self, name: String) -> String {
        new_name(name, &mut self.used)
    }

    /// Whether a type of the module is called this.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.used.contains(name)
    }

    /// The name of a type, or nothing if another module has it.
    pub(crate) fn get(&self, whole: &str) -> Option<&str> {
        self.types.get(whole).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::{of_type, of_variant, snake};

    // [PRG-74]
    #[test]
    fn names_have_the_form_of_the_language() {
        let names = [
            "unit_price",
            "unitPrice",
            "UnitPrice",
            "HTTPServer",
            "type",
            "x2",
            "URL",
        ];
        assert_eq!(
            names.map(snake),
            [
                "unit_price",
                "unit_price",
                "unit_price",
                "http_server",
                "type_",
                "x2",
                "url"
            ]
        );
        let names = ["ORDER_PAID", "order", "Option", "v1_order", "_"];
        assert_eq!(
            names.map(of_variant),
            ["OrderPaid", "Order", "Option_", "V1Order", "N"]
        );
        assert_eq!(["HTTPServer", "a_B"].map(of_type), ["HTTPServer", "AB"]);
    }
}
