//! Functions that nothing calls (ARC-21).

use asterion_check::Checked;
use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{Item, ItemKind, PackageId, Visibility};
use asterion_span::{ItemId, UnorderedMap, UnorderedSet};
use asterion_spec::SpecRule;

use crate::files::{File, Origin};
use crate::project::{LookedAt, Project, Resolved};

/// Finds what the checker found out about a declaration.
type FindChecked<'code> = dyn Fn(ItemId) -> Option<&'code Checked> + 'code;

/// The functions that each declaration uses.
type Uses = UnorderedMap<ItemId, Vec<ItemId>>;

/// Warns about the private functions of the code that is looked at that nothing reaches: not `main`, a
/// test, an implementation, a top-level value, or what other modules can use.
///
/// A function that only tests reach gets no warning, because most of them are there for the tests.
pub(crate) fn warnings(
    project: &Project<'_>,
    own: &[Resolved<'_>],
    checked: &FindChecked<'_>,
) -> Diagnostics {
    let mut uses = Uses::default();
    let mut starts = Vec::new();
    let mut private = Vec::new();
    for declaration in own {
        let item = declaration.item;
        if let Some(checked) = checked(item) {
            let functions = checked.uses.iter().map(|function| function.item);
            uses.insert(item, functions.collect());
        }
        let Some(found) = project.item(item) else {
            continue;
        };
        if is_for_its_module(project, found) {
            private.push(found);
        } else {
            starts.push(item);
        }
    }
    let reached = reached(&starts, &uses);
    private.retain(|found| !reached.contains(&found.id));
    let mut diagnostics = Diagnostics::default();
    for found in first_of(&private, &uses) {
        let name = project.text(found.id.name);
        let message =
            format!("the function `{name}` is never used; write `_{name}` if that is on purpose");
        let place = Location::node(found.id, found.name);
        diagnostics.warning(Report::new(SpecRule::ARC_21, place, message));
    }
    diagnostics
}

/// Whether warnings about the declarations of a file are for whoever compiles it. A function in an
/// example can be there only to be compiled (CMD-05).
pub(crate) fn is_looked_at(project: &Project<'_>, file: &File) -> bool {
    let looked_at = match project.looked_at {
        LookedAt::Program => PackageId::PROGRAM,
        LookedAt::Library(_) => PackageId::LIBRARY,
    };
    file.package == looked_at && file.origin != Origin::Example
}

/// Whether a declaration is a function that only code of its module can use, so that a warning
/// about it is possible.
fn is_for_its_module(project: &Project<'_>, found: &Item) -> bool {
    let file = project.file(found.id.file);
    let name = project.text(found.id.name);
    is_looked_at(project, file)
        && found.kind == ItemKind::Function
        && found.visibility == Visibility::Private
        && found.written_for.is_none()
        && name != "main"
        && !name.starts_with('_')
        && !is_twin(file, project, &name)
}

/// Whether it is a function of the standard library that the compiler calls in place of the one
/// without `_at` in its name, to say where the call is (MODE-26).
fn is_twin(file: &File, project: &Project<'_>, name: &str) -> bool {
    let twin = name
        .strip_suffix("_at")
        .filter(|_| file.package == PackageId::LIBRARY);
    twin.is_some_and(|twin| {
        let mut items = file.tree.items.iter();
        items.any(|item| project.text(item.id.name) == twin)
    })
}

/// What the declarations `from` use, also through others, and themselves.
fn reached(from: &[ItemId], uses: &Uses) -> UnorderedSet<ItemId> {
    let mut left = from.to_vec();
    let mut reached = UnorderedSet::default();
    while let Some(item) = left.pop() {
        if reached.insert(item) {
            left.extend(uses.get(&item).into_iter().flatten());
        }
    }
    reached
}

/// The functions that no other one of them uses. Without them, the others are not used either. Of
/// functions that use each other, it is the first one.
fn first_of<'project>(functions: &[&'project Item], uses: &Uses) -> Vec<&'project Item> {
    let mut covered = UnorderedSet::default();
    let mut first: Vec<&Item> = Vec::new();
    for function in functions {
        if covered.contains(&function.id) {
            continue;
        }
        let below = reached(&[function.id], uses);
        first.retain(|earlier| !below.contains(&earlier.id));
        for other in functions {
            if below.contains(&other.id) {
                covered.insert(other.id);
            }
        }
        first.push(function);
    }
    first
}
