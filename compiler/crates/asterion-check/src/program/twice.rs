//! Finds two functions with one name for one type: one in the file of the type, and one that the index adds
//! which passes the type on. A dot could mean both (MOD-45).

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{Head, Item, ItemKind, Owner, Signature, Visibility};
use asterion_span::{FileId, ItemId};
use asterion_spec::SpecRule;

use crate::context::Context;

/// Checks the functions of a type or an effect.
pub(crate) fn check(item: ItemId, context: &Context<'_>, diagnostics: &mut Diagnostics) {
    let program = context.program();
    let index = program.module_of(item);
    if index == item.file {
        return;
    }
    let beside = program.functions_beside(item, item.file).into_iter();
    let own = beside.filter(|function| {
        // One that only its own file knows is no function of the type for others.
        function.id.file == item.file && function.visibility != Visibility::Private
    });
    for own in own {
        let named = program.functions_named(item, own.id.name, item.file);
        let mut others = named.into_iter().filter(|other| other.id != own.id);
        let Some(other) = others.find(|other| are_alike(own, other, item, context)) else {
            continue;
        };
        let (name, of) = (context.text(own.id.name), context.text(item.name));
        let path = program.modules.path_of(index);
        let path = path.unwrap_or_else(|| "its module".to_owned());
        let message = format!(
            "`{path}` has a function `{name}` for `{of}`, and the file of `{of}` has one too"
        );
        let report = Report::new(SpecRule::MOD_45, place_in(index, other, context), message);
        let report = report.label(
            Location::node(own.id, own.name),
            format!("the one in the file of `{of}`"),
        );
        diagnostics.error(report.note(format!(
            "`{of}.{name}` could mean both: give one of them another name"
        )));
    }
}

/// Whether two functions are for a type in the same way, so that a dot cannot tell them apart: both take a
/// value of it first, or both give one. For an effect, both have it.
fn are_alike(one: &Item, other: &Item, item: ItemId, context: &Context<'_>) -> bool {
    let all = context.signatures;
    let (Some(one), Some(other)) = (all(one.id), all(other.id)) else {
        return false;
    };
    let is_both = |is_so: &dyn Fn(&Signature) -> bool| is_so(one) && is_so(other);
    let declared = context.program().item(item);
    if declared.is_some_and(|declared| matches!(declared.kind, ItemKind::Effect(_))) {
        return is_both(&|function| function.has_effect(item, all));
    }
    let owner = Owner::Named(item);
    is_both(&|function| function.first(all) == Some(Head::Of(owner)))
        || is_both(&|function| function.gives(owner, all))
}

/// Where an index names a function that it passes on, or declares it.
fn place_in(index: FileId, function: &Item, context: &Context<'_>) -> Location {
    let tree = (context.program().trees)(index);
    let passing = tree.imports.iter().filter(|import| import.passes_on());
    let mut passed_on = passing.flat_map(|import| &import.names);
    let there = passed_on.find(|imported| imported.name == function.id.name);
    there.map_or_else(
        || Location::node(function.id, function.name),
        |imported| Location::node(tree.imports_id, imported.node),
    )
}
