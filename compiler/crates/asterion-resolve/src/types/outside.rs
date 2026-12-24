//! Names for the outside: `user_id as "userId": u32`, and `type User as "camelCase"` for all names in
//! a type (TYP-67).

use asterion_diag::Report;
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxToken};

use crate::code::literals;
use crate::derive;
use crate::lowering::Lowering;

/// How the names in a type are written outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    Camel,
    Pascal,
    Snake,
    Kebab,
    Upper,
}

impl Style {
    const ALL: [Self; 5] = [
        Self::Camel,
        Self::Pascal,
        Self::Snake,
        Self::Kebab,
        Self::Upper,
    ];

    /// The text for it after `as`, which is written in the way that it stands for.
    fn text(self) -> &'static str {
        match self {
            Self::Camel => "camelCase",
            Self::Pascal => "PascalCase",
            Self::Snake => "snake_case",
            Self::Kebab => "kebab-case",
            Self::Upper => "UPPER_CASE",
        }
    }

    /// The way that the text after the name of a type stands for, if there is one.
    pub(crate) fn of(item: &ast::TypeDecl) -> Option<Self> {
        let text = literals::plain_text(&item.outside()?.text()?)?;
        Self::ALL.into_iter().find(|style| style.text() == text)
    }

    /// The name of the code `name`, written in this way.
    fn written(self, name: &str) -> String {
        let between = match self {
            Self::Camel | Self::Pascal => "",
            Self::Snake | Self::Upper => "_",
            Self::Kebab => "-",
        };
        let words = words(name).into_iter().enumerate();
        let words = words.map(|(position, word)| match self {
            Self::Pascal => capital(&word),
            Self::Camel if position > 0 => capital(&word),
            Self::Camel | Self::Snake | Self::Kebab => word,
            Self::Upper => word.to_uppercase(),
        });
        words.collect::<Vec<_>>().join(between)
    }
}

/// The words of a name in small letters. A capital letter after a small one or a digit begins a new
/// one, as in the options of `std/system/args` (PRG-52).
fn words(name: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut before = '_';
    for letter in name.chars() {
        let begins = letter.is_uppercase() && (before.is_lowercase() || before.is_ascii_digit());
        if begins || letter == '_' {
            words.push(String::new());
        }
        if letter != '_'
            && let Some(word) = words.last_mut()
        {
            word.extend(letter.to_lowercase());
        }
        before = letter;
    }
    words.retain(|word| !word.is_empty());
    words
}

fn capital(word: &str) -> String {
    let mut letters = word.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// The name for the outside of the field or variant `name`: its own, or as `style` says, or the one
/// in the code.
pub(crate) fn name(
    style: Option<Style>,
    name: &SyntaxToken,
    own: Option<&ast::OutsideName>,
) -> String {
    let own = own.and_then(ast::OutsideName::text);
    let own = own.and_then(|text| literals::plain_text(&text));
    own.unwrap_or_else(|| match style {
        Some(style) => style.written(name.text()),
        None => name.text().to_owned(),
    })
}

/// A field or a variant, with its name for the outside.
pub(crate) struct Named {
    pub(crate) name: SyntaxToken,
    pub(crate) outside: String,
}

impl Lowering<'_> {
    /// Reports names for the outside that are wrong: an empty one, and one that two have. `what` is
    /// what they name, such as "fields".
    pub(crate) fn check_outside(&mut self, what: &str, all: &[Named]) {
        for (position, Named { name, outside }) in all.iter().enumerate() {
            let node = self.node(name.clone());
            if outside.is_empty() || outside.contains(char::is_control) {
                let message = format!(
                    "the name of `{}` for the outside is empty or has a character that cannot be \
                     shown, such as the end of a line",
                    name.text()
                );
                self.error(SpecRule::TYP_67, node, message);
                continue;
            }
            let mut before = all.iter().take(position);
            // Two with the same name in the code are reported already.
            let first =
                before.find(|other| other.outside == *outside && other.name.text() != name.text());
            if let Some(first) = first {
                let message = format!("two {what} are called `{outside}` outside");
                let report = Report::new(SpecRule::TYP_67, self.place(node), message);
                let first = self.place(self.node(first.name.clone()));
                self.diagnostics.error(report.label(first, "the first one"));
            }
        }
    }

    /// Reports what is wrong with `as` after the name of a type, and names for the outside that
    /// nothing uses.
    pub(crate) fn check_outside_of(&mut self, item: &ast::TypeDecl) {
        let is_name = |kind| matches!(kind, SyntaxKind::OutsideName | SyntaxKind::OtherNames);
        let mut nodes = item.syntax().descendants();
        let Some(first) = nodes.find(|node| is_name(node.kind())) else {
            return;
        };
        let node = self.node(first);
        if let Some(outside) = item.outside() {
            // The parser has reported that it is no text.
            if outside.text().is_none() {
                return;
            }
            let has_names = item.fields().is_some() || item.variants().next().is_some();
            if !has_names {
                let message = "`as` says how the names in a type are written outside, and this type \
                               has no fields or variants";
                self.error(SpecRule::TYP_67, node, message);
                return;
            }
            if Style::of(item).is_none() {
                self.error(SpecRule::TYP_67, node, unknown_style());
                return;
            }
        }
        let list = item.deriving().into_iter().flat_map(|list| list.traits());
        let mut traits = list.filter_map(|derived| derived.name());
        if !traits.any(|name| derive::signature::uses_outside_names(&name)) {
            let message = "nothing reads or writes values of this type with its names for the \
                           outside; add what does, such as `deriving (Codec)`";
            self.error(SpecRule::TYP_67, node, message);
        }
    }
}

/// The message about a text after the name of a type that is no style.
fn unknown_style() -> String {
    let [first, second, third, fourth, last] =
        Style::ALL.map(|style| format!("`\"{}\"`", style.text()));
    format!(
        "after the name of a type, `as` says how all names in it are written outside: {first}, \
         {second}, {third}, {fourth}, or {last}"
    )
}

#[cfg(test)]
mod tests {
    use super::Style;

    // [TYP-67]
    #[test]
    fn each_style_is_written_as_it_says() {
        for style in Style::ALL {
            let name = style.text().replace('-', "_");
            assert_eq!(style.written(&name), style.text());
        }
        for (style, name, written) in [
            (Style::Camel, "user_id", "userId"),
            (Style::Camel, "InProgress", "inProgress"),
            (Style::Camel, "user_id2", "userId2"),
            (Style::Pascal, "user_id", "UserId"),
            (Style::Snake, "InProgress", "in_progress"),
            (Style::Snake, "S3Bucket", "s3_bucket"),
            (Style::Kebab, "InProgress", "in-progress"),
            (Style::Upper, "InProgress", "IN_PROGRESS"),
        ] {
            assert_eq!(style.written(name), written);
        }
    }
}
