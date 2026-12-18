//! Which public traits each type of the standard library implements, for the library page.

use std::collections::{BTreeMap, BTreeSet};

use asterion_syntax::SyntaxNode;
use asterion_syntax::ast::{AstNode, DerivingClause, Impl, Trait, TypeDecl};

/// The public traits of each type, by the name of the type. The names of public types are unique
/// in the standard library, so the name alone says which type an `impl` is for.
#[derive(Default)]
pub(super) struct Traits {
    /// The names of the public traits, in the order the modules declare them.
    order: Vec<String>,
    /// The traits that a type implements, derived or written anywhere in the library.
    of_type: BTreeMap<String, BTreeSet<String>>,
}

impl Traits {
    /// Collects the traits from the text of every module, the prelude first.
    pub(super) fn collect<'text>(texts: impl Iterator<Item = &'text str> + Clone) -> Self {
        let mut traits = Self::default();
        for text in texts.clone() {
            let parsed = asterion_syntax::parse(text);
            for node in parsed.syntax().children() {
                traits.add_trait(&node);
            }
        }
        for text in texts {
            let parsed = asterion_syntax::parse(text);
            for node in parsed.syntax().children() {
                traits.add_implementations(&node);
            }
        }
        traits
    }

    /// The traits of a type in one line, such as `Eq, Debug, Display`, or `None` if it has none.
    pub(super) fn line(&self, type_name: &str) -> Option<String> {
        let found = self.of_type.get(type_name)?;
        let ordered: Vec<&str> = self
            .order
            .iter()
            .filter(|name| found.contains(*name))
            .map(String::as_str)
            .collect();
        (!ordered.is_empty()).then(|| ordered.join(", "))
    }

    fn add_trait(&mut self, node: &SyntaxNode) {
        let Some(declared) = Trait::cast(node.clone()) else {
            return;
        };
        let is_public = declared.visibility().is_some();
        if let (true, Some(name)) = (is_public, declared.name()) {
            self.order.push(name.text().to_owned());
        }
    }

    fn add_implementations(&mut self, node: &SyntaxNode) {
        if let Some(declared) = TypeDecl::cast(node.clone()) {
            let name = declared.name().map(|name| name.text().to_owned());
            if let (Some(name), Some(deriving)) = (name, declared.deriving()) {
                for derived in derived_names(&deriving) {
                    self.insert(&name, derived);
                }
            }
        } else if let Some(written) = Impl::cast(node.clone()) {
            let target = written.target().map(|target| head(target.syntax()));
            let name = written.trait_name().map(|name| text(name.syntax()));
            if let (Some(Some(target)), Some(name)) = (target, name) {
                self.insert(&target, name);
            }
        }
    }

    fn insert(&mut self, type_name: &str, trait_name: String) {
        let traits = self.of_type.entry(type_name.to_owned()).or_default();
        traits.insert(trait_name);
    }
}

/// The traits that a `deriving` clause names. `Codec` stands for `Encode` and `Decode` (TYP-39).
fn derived_names(deriving: &DerivingClause) -> Vec<String> {
    let mut names = Vec::new();
    for derived in deriving.traits() {
        let Some(name) = derived.name() else {
            continue;
        };
        let name = text(name.syntax());
        if name == "Codec" {
            names.extend(["Encode".to_owned(), "Decode".to_owned()]);
        } else {
            names.push(name);
        }
    }
    names
}

/// The name of a type without its arguments: `Option` for `Option[T]`. A tuple has no name.
fn head(node: &SyntaxNode) -> Option<String> {
    let written = text(node);
    let name = written.split('[').next().unwrap_or_default().trim();
    let is_name = name.starts_with(|first: char| first.is_ascii_uppercase());
    is_name.then(|| name.to_owned())
}

fn text(node: &SyntaxNode) -> String {
    let tokens = asterion_syntax::descendant_tokens(node);
    let words = tokens.filter(|token| !token.kind().is_trivia());
    words.map(|token| token.text().to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::Traits;

    #[test]
    fn written_and_derived_traits_are_listed_in_the_order_of_the_traits() {
        let prelude = "pub trait Eq {}\npub trait Debug {}\npub trait Display {}\ntrait Step {}\n";
        let json = "pub trait Encode {}\npub trait Decode {}\n";
        let module = "pub type Kind = | Get deriving (Debug, Eq, Codec)\n\
                      impl Display for Kind { fn display(self) -> String { \"\" } }\n\
                      impl Step for Kind {}\n\
                      impl[T] Eq for Box[T] {}\nimpl Eq for (Kind, Kind) {}\n";
        let traits = Traits::collect([prelude, json, module].into_iter());
        let expected = "Eq, Debug, Display, Encode, Decode";
        assert_eq!(traits.line("Kind").as_deref(), Some(expected));
        assert_eq!(traits.line("Box").as_deref(), Some("Eq"));
        assert_eq!(traits.line("Other"), None);
    }
}
