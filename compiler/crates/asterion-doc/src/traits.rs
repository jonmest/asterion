//! Which public traits each type implements, for its documentation.

use std::collections::{BTreeMap, BTreeSet};

use asterion_syntax::SyntaxNode;
use asterion_syntax::ast::{AstNode, Impl, Import, ImportList, Trait, TypeDecl};

use crate::modules;

/// The public traits of each type, by the name of the type. Two types that share a name in different
/// modules get the traits of both.
#[derive(Default)]
pub(crate) struct Traits {
    /// The names of the public traits, in the order the modules declare them or pass them on.
    order: Vec<String>,
    /// The traits that a type implements, derived or written anywhere in the library.
    of_type: BTreeMap<String, BTreeSet<String>>,
    /// The names in each name for several traits (TYP-101).
    several: BTreeMap<String, Vec<String>>,
}

impl Traits {
    /// Collects the traits from the text of every module, the prelude first.
    pub(crate) fn collect<'text>(texts: impl Iterator<Item = &'text str> + Clone) -> Self {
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

    /// The traits of a type, such as `Eq`, `Debug`, and `Display`.
    pub(crate) fn of(&self, type_name: &str) -> Vec<String> {
        let found = self.of_type.get(type_name);
        let is_found = |name: &&String| found.is_some_and(|found| found.contains(*name));
        self.order.iter().filter(is_found).cloned().collect()
    }

    /// The types that implement a trait, or all those that a name for several stands for.
    pub(crate) fn types_with(&self, name: &str) -> Vec<String> {
        let wanted = self.parts(name);
        let with_it = self.of_type.iter();
        let with_it = with_it.filter(|(_, traits)| wanted.iter().all(|name| traits.contains(name)));
        with_it.map(|(of, _)| of.clone()).collect()
    }

    /// The traits that a name stands for: itself, or those of a name for several.
    fn parts(&self, name: &str) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut found = Vec::new();
        let mut left = vec![name.to_owned()];
        while let Some(name) = left.pop() {
            if !seen.insert(name.clone()) {
                continue;
            }
            match self.several.get(&name) {
                Some(parts) => left.extend(parts.iter().rev().cloned()),
                None => found.push(name),
            }
        }
        found
    }

    fn add_trait(&mut self, node: &SyntaxNode) {
        // One that an index passes on has the place that the index gives it.
        if let Some(import) = Import::cast(node.clone()) {
            let names = import.names().filter(|_| import.visibility().is_some());
            let names = names.iter().flat_map(ImportList::names);
            let names = names.filter_map(|name| modules::name(name.syntax()));
            for name in names {
                self.add_to_order(name);
            }
            return;
        }
        let Some(declared) = Trait::cast(node.clone()) else {
            return;
        };
        let is_public = declared.visibility().is_some();
        let Some(name) = declared.name() else {
            return;
        };
        let name = name.text().to_owned();
        if let Some(parts) = declared.parts() {
            // The name of a trait can have that of its module before it.
            let parts = parts.names().map(|part| text(part.syntax()));
            let parts = parts.map(|part| last(&part));
            self.several.insert(name, parts.collect());
        } else if is_public {
            self.add_to_order(name);
        }
    }

    fn add_to_order(&mut self, name: String) {
        if !self.order.contains(&name) {
            self.order.push(name);
        }
    }

    fn add_implementations(&mut self, node: &SyntaxNode) {
        if let Some(declared) = TypeDecl::cast(node.clone()) {
            let name = declared.name().map(|name| name.text().to_owned());
            if let (Some(name), Some(deriving)) = (name, declared.deriving()) {
                let derived = deriving.traits().filter_map(|derived| derived.name());
                let parts = derived.flat_map(|of| self.parts(&last(&text(of.syntax()))));
                let parts: Vec<_> = parts.collect();
                for of in parts {
                    self.insert(&name, of);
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

/// `Encode` in `encoding.Encode`.
fn last(name: &str) -> String {
    name.rsplit('.').next().unwrap_or(name).to_owned()
}

/// The name of a type without its arguments: `Option` for `Option[T]`. A tuple has no name.
fn head(node: &SyntaxNode) -> Option<String> {
    let written = text(node);
    let name = written.split('[').next().unwrap_or_default().trim();
    // A type of numbers, such as `i32`, has a small letter.
    let is_name = name.starts_with(|first: char| first.is_ascii_alphabetic());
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
        let json = "pub trait Encode {}\npub trait Decode {}\npub trait Codec = Encode + Decode\n";
        let module = "pub type Kind = | Get deriving (Debug, Eq, Codec)\n\
                      impl Display for Kind { fn display(self) -> String { \"\" } }\n\
                      impl Step for Kind {}\n\
                      impl[T] Eq for Box[T] {}\nimpl Eq for (Kind, Kind) {}\n";
        let traits = Traits::collect([prelude, json, module].into_iter());
        let expected = ["Eq", "Debug", "Display", "Encode", "Decode"];
        assert_eq!(traits.of("Kind"), expected);
        assert_eq!(traits.of("Box"), ["Eq"]);
        assert!(traits.of("Other").is_empty());
        assert_eq!(traits.types_with("Eq"), ["Box", "Kind"]);
        assert_eq!(traits.types_with("Codec"), ["Kind"]);
    }
}
