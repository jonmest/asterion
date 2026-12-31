//! Names for several traits: `trait Codec = Encode + Decode` (TYP-101). What each of them stands for is
//! found out before any other declaration is resolved, so that every later step sees only traits.

use asterion_diag::{Diagnostics, ErrorReported, Location, Report};
use asterion_span::{FileId, ItemId, NodeId, UnorderedMap, UnorderedSet};
use asterion_spec::SpecRule;
use asterion_syntax::ast;

use crate::lowering::Lowering;
use crate::modules::names::Names;
use crate::modules::packages::Modules;
use crate::source_map::{Declaration, Read};

/// A trait, or the proof that one could not be found.
type Part = Result<ItemId, ErrorReported>;

/// What one name stands for.
#[derive(Debug, Clone)]
struct TraitName {
    /// The declaration of the name.
    item: ItemId,
    /// The traits, each once. None of them is such a name.
    parts: Vec<Part>,
    /// The message about a name that stands for itself, directly or through others.
    circular: Option<Report>,
}

/// The names for several traits of a program, in the order of the declarations. There are few.
#[derive(Debug, Clone, Default)]
pub struct TraitNames {
    named: Vec<TraitName>,
    /// Where each of them is in `named`.
    positions: UnorderedMap<ItemId, usize>,
}

/// A declaration with the names that its code can use.
pub struct Declared<'program> {
    /// The declaration.
    pub declaration: &'program Declaration,
    /// The names in its module.
    pub names: Names<'program>,
    /// The proof that the parser reported errors in its file, if it did.
    pub syntax_error: Option<ErrorReported>,
}

impl TraitNames {
    /// These names and those among `declared`.
    #[must_use]
    pub fn with<'program>(&self, declared: impl Iterator<Item = Declared<'program>>) -> Self {
        let direct: Vec<Direct> = declared.filter_map(|one| Direct::of(&one)).collect();
        let mut positions = UnorderedMap::default();
        for (position, one) in direct.iter().enumerate() {
            positions.insert(one.item, position);
        }
        let find = |item: ItemId| direct.get(*positions.get(&item)?);
        let mut all = self.clone();
        for one in &direct {
            let found = self.whole(one, &find);
            all.positions.insert(found.item, all.named.len());
            all.named.push(found);
        }
        all
    }

    /// The same names without those of some files.
    #[must_use]
    pub fn without(&self, files: &UnorderedSet<FileId>) -> Self {
        let mut kept = Self::default();
        for name in &self.named {
            if !files.contains(&name.item.file) {
                kept.positions.insert(name.item, kept.named.len());
                kept.named.push(name.clone());
            }
        }
        kept
    }

    /// Follows the names in `one` until only traits are left.
    fn whole<'direct>(
        &self,
        one: &Direct,
        find: &impl Fn(ItemId) -> Option<&'direct Direct>,
    ) -> TraitName {
        let mut parts = Vec::new();
        let mut is_circular = false;
        let mut seen = UnorderedSet::default();
        let mut left: Vec<Part> = one.parts.iter().rev().copied().collect();
        while let Some(part) = left.pop() {
            if let Some(inner) = part.ok().and_then(find) {
                is_circular |= inner.item == one.item;
                if inner.item != one.item && seen.insert(inner.item) {
                    left.extend(inner.parts.iter().rev());
                }
            } else if let Some(known) = part.ok().and_then(|part| self.parts(part)) {
                left.extend(known.iter().rev());
            } else if !parts.contains(&part) {
                parts.push(part);
            }
        }
        let circular = is_circular.then(|| one.circular());
        if let Some(report) = &circular {
            // The signature of the name reports it.
            parts.push(Err(Diagnostics::default().error(report.clone())));
        }
        TraitName {
            item: one.item,
            parts,
            circular,
        }
    }

    fn find(&self, item: ItemId) -> Option<&TraitName> {
        self.named.get(*self.positions.get(&item)?)
    }

    /// The traits that `item` stands for, if it is a name for several.
    #[must_use]
    pub fn parts(&self, item: ItemId) -> Option<&[Part]> {
        Some(&self.find(item)?.parts)
    }

    /// The names that stand for the trait `of` and others.
    pub(crate) fn with_part(&self, of: ItemId) -> impl Iterator<Item = ItemId> {
        let named = self.named.iter();
        let named = named.filter(move |name| name.parts.contains(&Ok(of)));
        named.map(|name| name.item)
    }

    /// A name of the standard library that stands for `of` and others of these traits, and for nothing
    /// else, for a message that would list them all.
    #[must_use]
    pub fn shorter(&self, of: ItemId, traits: &[ItemId], modules: &Modules) -> Option<ItemId> {
        let is_it = |name: &&TraitName| {
            let is_there = |part: &Part| part.is_ok_and(|part| traits.contains(&part));
            modules.is_in_library(name.item.file)
                && name.parts.len() > 1
                && name.parts.contains(&Ok(of))
                && name.parts.iter().all(is_there)
        };
        Some(self.named.iter().find(is_it)?.item)
    }
}

/// A name for several traits as it is written. Its parts can be such names themselves.
struct Direct {
    item: ItemId,
    name: String,
    /// The place of the name.
    node: NodeId,
    parts: Vec<Part>,
}

impl Direct {
    fn of(declared: &Declared<'_>) -> Option<Self> {
        let ast::Item::Trait(item) = &declared.declaration.syntax else {
            return None;
        };
        let (parts, name) = (item.parts()?, item.name()?);
        let mut lowering = Lowering::new(
            &declared.names,
            declared.declaration,
            declared.syntax_error,
            Read::WithoutCode,
        );
        // The signature of the name has the messages about its parts.
        let parts = parts.names().map(|part| lowering.trait_name(&part));
        let parts = parts.collect();
        Some(Self {
            item: declared.declaration.id,
            name: name.text().to_owned(),
            node: lowering.node(name),
            parts,
        })
    }

    fn circular(&self) -> Report {
        let message = format!(
            "`{}` is declared with itself: write the names of other traits after the `=`",
            self.name
        );
        let place = Location::node(self.item, self.node);
        Report::new(SpecRule::TYP_101, place, message)
    }
}

impl Lowering<'_> {
    /// What the name for several traits that is declared here stands for, after the messages about it.
    pub(crate) fn traits_of_name(&mut self, parts: &ast::TraitParts) -> Vec<Part> {
        for part in parts.names() {
            let _is_known = self.trait_name(&part);
        }
        let named = self.names.program.trait_names;
        let Some(name) = named.find(self.item) else {
            return Vec::new();
        };
        if let Some(report) = &name.circular {
            self.diagnostics.error(report.clone());
        }
        name.parts.clone()
    }
}
