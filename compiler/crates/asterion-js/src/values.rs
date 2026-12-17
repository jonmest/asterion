//! Values that are written out, and the names of fields.

use asterion_core::{Integer, Literal};

pub(crate) fn literal(literal: &Literal) -> String {
    match literal {
        // Ordinary numbers cannot hold all values of these types (TYP-05).
        Literal::Integer(value, Integer::I64 | Integer::U64) => format!("{value}n"),
        Literal::Integer(value, _) => value.to_string(),
        // This is an ordinary number in JavaScript as well.
        Literal::Float(digits, _) => digits.clone(),
        Literal::Char(value) => string(&value.to_string()),
        Literal::Bool(value) => value.to_string(),
        Literal::String(text) => string(text),
        Literal::Unit => "undefined".to_owned(),
    }
}

/// Text in quotes.
pub(crate) fn string(text: &str) -> String {
    format!("\"{}\"", escaped(text, &['"', '\\']))
}

/// Text between the values of a template, which is in backquotes.
pub(crate) fn in_template(text: &str) -> String {
    escaped(text, &['`', '$', '\\'])
}

/// Text with a `\` before the characters that mean something else.
fn escaped(text: &str, special: &[char]) -> String {
    let mut quoted = String::new();
    for character in text.chars() {
        match character {
            _ if special.contains(&character) => quoted.extend(['\\', character]),
            '\n' => quoted.push_str("\\n"),
            _ if character.is_control() => {
                quoted.extend(character.escape_unicode());
            }
            _ => quoted.push(character),
        }
    }
    quoted
}

/// The name of a field of a record or variant. Variants keep their own name in `tag`.
pub(crate) fn field<'name>(variant: Option<&str>, name: &'name str) -> &'name str {
    if variant.is_some() && name == "tag" {
        "tag$"
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn text_is_quoted() {
        assert_eq!(super::string("a \"b\" \\ å"), r#""a \"b\" \\ å""#);
        assert_eq!(super::string("a\nb\0"), r#""a\nb\u{0}""#);
    }
}
