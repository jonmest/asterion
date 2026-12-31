//! The messages for the traits that the types of a `deriving (Remote)` effect need (PRG-20).

use asterion_diag::{Location, Report};
use asterion_resolve::{Derived, PackageId, SignatureKind};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use super::remote::{Group, Role, Scan};
use super::remote_path;
use crate::traits::declared;
use crate::types::display::Writer;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Unifier;

/// What to write instead of `Result`.
const RESULT_ADVICE: &str = "an operation that can fail is written `-> T does Fail[X]`, where `T` \
                             is the result and `X` is the failure; both need `Encode` and `Decode`";

// [PRG-24]
const STREAM_ADVICE: &str = "an operation that gives values over time has the result `Feed[T]` of \
                             `std/net/remote`, because its two sides read them with different effects: \
                             the service makes one with `Feed.new(stream)`";

/// What to add to the report for one type.
struct Advice {
    label: Option<(Location, String)>,
    notes: Vec<String>,
}

impl Scan<'_, '_> {
    pub(super) fn reports(&mut self, groups: &[Group]) -> Vec<Report> {
        let mut reports = Vec::new();
        for group in groups {
            reports.push(self.report(group));
        }
        reports
    }

    fn report(&mut self, group: &Group) -> Report {
        let traits = self.without_implied(&group.traits);
        let names: Vec<_> = traits.iter().map(|of| self.context.text(of.name)).collect();
        let missing = self.text(group.ty);
        let effect = self.context.text(self.item.name);
        let phrase = group.role.phrase();
        let message = format!(
            "`{missing}` cannot be sent in {phrase} of `{effect}`: it does not implement {}",
            join_traits(&names)
        );
        let place = Location::node(self.item, group.node);
        let mut report = Report::new(SpecRule::PRG_20, place, message);
        if group.written != group.ty {
            report = report.note(self.path_note(group));
        }
        let advice = self.advice(group, &traits);
        for note in advice.notes {
            report = report.note(note);
        }
        if let Some((location, label)) = advice.label {
            report = report.label(location, label);
        }
        report
    }

    fn text(&self, ty: TyId) -> String {
        let writer = Writer {
            context: self.context,
            generics: &self.signature.generics,
            types: &self.unifier,
        };
        writer.text(ty)
    }

    /// The traits that are not already required by another of them.
    fn without_implied(&self, traits: &[ItemId]) -> Vec<ItemId> {
        let implied = |of: ItemId| {
            let others = traits.iter().filter(|other| **other != of);
            let mut required =
                others.flat_map(|other| declared::with_required(*other, &self.context));
            required.any(|other| other == of)
        };
        traits.iter().copied().filter(|of| !implied(*of)).collect()
    }

    fn path_note(&mut self, group: &Group) -> String {
        let from = self.text(group.written);
        let to = self.text(group.ty);
        let path = remote_path::path(
            self.context,
            &mut self.unifier,
            self.item,
            group.written,
            group.ty,
        );
        match path {
            Some(steps) if !steps.is_empty() => {
                format!(
                    "the path to `{to}` is `{from}` -> {} -> `{to}`",
                    steps.join(" -> ")
                )
            }
            _ => format!("`{to}` is inside `{from}`, which cannot be sent either"),
        }
    }

    fn advice(&self, group: &Group, traits: &[ItemId]) -> Advice {
        let Some(item) = named_item(&self.unifier, group.ty) else {
            return Advice {
                label: None,
                notes: vec![self.builtin_advice(group, traits)],
            };
        };
        if Some(item) == self.context.prelude_type("Result") && group.role == Role::Answer {
            return Advice {
                label: None,
                notes: vec![RESULT_ADVICE.to_owned()],
            };
        }
        if self.context.is_stream(item) {
            return Advice {
                label: None,
                notes: vec![STREAM_ADVICE.to_owned()],
            };
        }
        if self.can_edit(item) {
            return self.deriving_advice(item, traits);
        }
        let name = self.context.text(item.name);
        let place = if self.context.program().modules.is_in_library(item.file) {
            "the library"
        } else {
            "another package"
        };
        let clause = self.additions(&[], traits).join(", ");
        let note = format!(
            "`{name}` is declared in {place}; write the implementation there, or write a type of \
             your own with `deriving ({clause})` and use it"
        );
        Advice {
            label: None,
            notes: vec![note],
        }
    }

    fn builtin_advice(&self, group: &Group, traits: &[ItemId]) -> String {
        if matches!(self.unifier.get(group.ty), Ty::Function(_)) {
            return "a function cannot be sent to another program; send the data that it would \
                    work on, and let the service run the code"
                .to_owned();
        }
        let name = self.text(group.ty);
        let clause = self.additions(&[], traits).join(", ");
        format!(
            "`{name}` is built into the language; write a type of your own with `deriving \
             ({clause})` and use it"
        )
    }

    fn can_edit(&self, item: ItemId) -> bool {
        let modules = self.context.program().modules;
        let package = modules.package_of(item.file);
        package != PackageId::LIBRARY && package == modules.package_of(self.item.file)
    }

    /// The names to add to the traits `existing` after `deriving`, with a name for several traits of the
    /// library where all of these are missing, as `Codec` for both halves of JSON.
    fn additions(&self, existing: &[Derived], missing: &[ItemId]) -> Vec<String> {
        let is_there = |of: &ItemId| existing.iter().any(|derived| derived.of == Ok(*of));
        let left: Vec<ItemId> = missing.iter().filter(|of| !is_there(of)).copied().collect();
        let program = self.context.program();
        let mut added = Vec::new();
        for of in &left {
            let several = program.trait_names.shorter(*of, &left, program.modules);
            let name = self.context.text(several.unwrap_or(*of).name);
            if !added.contains(&name) {
                added.push(name);
            }
        }
        added
    }

    fn deriving_advice(&self, item: ItemId, traits: &[ItemId]) -> Advice {
        let signature = (self.context.signatures)(item).map(|signature| &signature.kind);
        let existing = match signature {
            Some(SignatureKind::Type(_, derived)) => &derived[..],
            _ => &[],
        };
        let mut clause: Vec<String> = Vec::new();
        let mut before = None;
        for derived in existing {
            let text = self.context.text(derived.written);
            // A name for several traits is there once for each of them.
            if before.replace(derived.node) != Some(derived.node) && !text.is_empty() {
                clause.push(text);
            }
        }
        clause.extend(self.additions(existing, traits));
        let label = format!("write `deriving ({})` here", clause.join(", "));
        let node = self
            .context
            .program()
            .item(item)
            .map_or(NodeId::ROOT, |item| item.name);
        Advice {
            label: Some((Location::node(item, node), label)),
            notes: Vec::new(),
        }
    }
}

fn named_item(unifier: &Unifier, ty: TyId) -> Option<ItemId> {
    match *unifier.get(ty) {
        Ty::Named(item, _) => Some(item),
        Ty::Error(_)
        | Ty::Primitive(_)
        | Ty::Array(_)
        | Ty::Param(_)
        | Ty::Associated(_)
        | Ty::Tuple(_)
        | Ty::Function(_)
        | Ty::Row(_)
        | Ty::Effect(..)
        | Ty::Shared(_)
        | Ty::Variable(_) => None,
    }
}

/// Joins trait names as `a, b, and c`.
fn join_traits(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [only] => format!("`{only}`"),
        [one, two] => format!("`{one}` and `{two}`"),
        _ => {
            let mut text = String::new();
            for (position, name) in names.iter().enumerate() {
                if position > 0 {
                    let last = position + 1 == names.len();
                    text.push_str(if last { ", and " } else { ", " });
                }
                text.push('`');
                text.push_str(name);
                text.push('`');
            }
            text
        }
    }
}
