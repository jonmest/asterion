//! Names for the outside: `user_id as "userId": u32`, and `Codec(names: "camelCase")` for all names that
//! a derived trait writes (TYP-67).

use asterion_diag::Report;
use asterion_span::{Symbol, SymbolTable, UnorderedMap, UnorderedSet};
use asterion_spec::SpecRule;
use asterion_syntax::{SyntaxToken, ast};

use crate::code::literals;
use crate::lowering::Lowering;
use crate::signature::{Field, Variant};

/// How a derived trait writes the names in a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameStyle {
    /// `userId`
    Camel,
    /// `UserId`
    Pascal,
    /// `user_id`
    Snake,
    /// `user-id`
    Kebab,
    /// `USER_ID`
    Upper,
}

impl NameStyle {
    pub(crate) const ALL: [Self; 5] = [
        Self::Camel,
        Self::Pascal,
        Self::Snake,
        Self::Kebab,
        Self::Upper,
    ];

    /// The text for it after `names:`, which is written in the way that it stands for.
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::Camel => "camelCase",
            Self::Pascal => "PascalCase",
            Self::Snake => "snake_case",
            Self::Kebab => "kebab-case",
            Self::Upper => "UPPER_CASE",
        }
    }

    /// The way that a text stands for, if there is one.
    pub(crate) fn read(text: &ast::StringLit) -> Option<Self> {
        let text = literals::plain_text(text)?;
        Self::ALL.into_iter().find(|style| style.text() == text)
    }

    /// The way that stands after a derived trait. A text that stands for none is reported by the type.
    pub(crate) fn of(derived: &ast::DerivedTrait) -> Option<Self> {
        Self::read(&derived.style()?.text()?)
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

/// The text after `as`, if a field or a variant has a name of its own for the outside.
pub(crate) fn own_name(own: Option<&ast::OutsideName>) -> Option<String> {
    literals::plain_text(&own?.text()?)
}

/// The name for the outside of the field or variant `name`: its `own`, or as `style` says, or the one in
/// the code.
pub(crate) fn name(style: Option<NameStyle>, name: &str, own: Option<&str>) -> String {
    match (own, style) {
        (Some(own), _) => own.to_owned(),
        (None, Some(style)) => style.written(name),
        (None, None) => name.to_owned(),
    }
}

fn symbol(
    style: Option<NameStyle>,
    name: Symbol,
    own: Option<Symbol>,
    symbols: &SymbolTable,
) -> Symbol {
    match (own, style) {
        (Some(own), _) => own,
        (None, Some(style)) => symbols.intern(&style.written(&symbols.text(name))),
        (None, None) => name,
    }
}

impl Field {
    /// Its name for the outside, as a derived trait with `style` writes it (TYP-67).
    #[must_use]
    pub fn outside(&self, style: Option<NameStyle>, symbols: &SymbolTable) -> Symbol {
        symbol(style, self.name, self.own_name, symbols)
    }
}

impl Variant {
    /// Its name for the outside, as a derived trait with `style` writes it (TYP-67).
    #[must_use]
    pub fn outside(&self, style: Option<NameStyle>, symbols: &SymbolTable) -> Symbol {
        symbol(style, self.name, self.own_name, symbols)
    }
}

/// A field or a variant, with its own name for the outside if it has one.
pub(crate) struct Named {
    pub(crate) name: SyntaxToken,
    pub(crate) own: Option<String>,
}

impl Named {
    fn outside(&self, style: Option<NameStyle>) -> String {
        name(style, self.name.text(), self.own.as_deref())
    }
}

impl Lowering<'_> {
    /// Reports names for the outside that are wrong: an empty one, and one that two have for one trait.
    /// `what` is what they name, such as "fields", and `styles` are the ways in which the traits of the
    /// type write them.
    pub(crate) fn check_outside(
        &mut self,
        what: &str,
        all: &[Named],
        styles: &[Option<NameStyle>],
    ) {
        for Named { name, own } in all {
            let is_wrong = |own: &String| own.is_empty() || own.contains(char::is_control);
            if own.as_ref().is_some_and(is_wrong) {
                let message = format!(
                    "the name of `{}` for the outside is empty or has a character that cannot be \
                     shown, such as the end of a line",
                    name.text()
                );
                self.error(SpecRule::TYP_67, self.node(name.clone()), message);
            }
        }
        // One message for each of them, also if several traits write them in the same way.
        let mut reported = UnorderedSet::default();
        for style in styles {
            let mut seen: UnorderedMap<String, &Named> = UnorderedMap::default();
            for named in all {
                let outside = named.outside(*style);
                let Some(first) = seen.get(&outside) else {
                    seen.insert(outside, named);
                    continue;
                };
                // Two with the same name in the code are reported already.
                let is_known = first.name.text() == named.name.text();
                if is_known || !reported.insert(named.name.text_range()) {
                    continue;
                }
                let message = format!("two {what} are called `{outside}` outside");
                let place = self.place(self.node(named.name.clone()));
                let report = Report::new(SpecRule::TYP_67, place, message);
                let first = self.place(self.node(first.name.clone()));
                self.diagnostics.error(report.label(first, "the first one"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::NameStyle;

    // [TYP-67]
    #[test]
    fn each_style_is_written_as_it_says() {
        for style in NameStyle::ALL {
            let name = style.text().replace('-', "_");
            assert_eq!(style.written(&name), style.text());
        }
        for (style, name, written) in [
            (NameStyle::Camel, "user_id", "userId"),
            (NameStyle::Camel, "InProgress", "inProgress"),
            (NameStyle::Camel, "user_id2", "userId2"),
            (NameStyle::Pascal, "user_id", "UserId"),
            (NameStyle::Snake, "InProgress", "in_progress"),
            (NameStyle::Snake, "S3Bucket", "s3_bucket"),
            (NameStyle::Kebab, "InProgress", "in-progress"),
            (NameStyle::Upper, "InProgress", "IN_PROGRESS"),
        ] {
            assert_eq!(style.written(name), written);
        }
    }
}
