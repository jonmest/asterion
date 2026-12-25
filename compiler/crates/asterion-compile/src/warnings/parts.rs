//! What is `pub` in a part of an index, and what no other package can reach (MOD-40).

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{Modules, SignatureKind, Visibility};
use asterion_span::ItemId;
use asterion_spec::SpecRule;

use crate::project::{Project, Resolved};
use crate::warnings::unreached;

/// Warns about the declarations with `pub` in the parts of an index that others cannot import, and that
/// are no functions of a type, a trait, or an effect which the index passes on.
pub(crate) fn warnings(
    project: &Project<'_>,
    modules: &Modules,
    own: &[Resolved<'_>],
) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    for declaration in own {
        let id = declaration.item;
        let Some(index) = modules.index_of(id.file) else {
            continue;
        };
        let Some(item) = project.item(id) else {
            continue;
        };
        let is_open = item.visibility == Visibility::Public && item.has_own_name();
        if !is_open
            || item.written_for.is_some()
            || !unreached::is_looked_at(project, project.file(id.file))
            || is_found(project, modules, declaration)
        {
            continue;
        }
        let name = project.text(id.name);
        let path = |file| {
            modules
                .path_of(file)
                .unwrap_or_else(|| "the prelude".to_owned())
        };
        let (part, index) = (path(id.file), path(index));
        let message = format!("`{name}` is `pub`, but no other package can use it");
        let place = Location::node(id, item.name);
        let report = Report::new(SpecRule::MOD_40, place, message);
        diagnostics.warning(report.note(format!(
            "`{part}` is a part of `{index}`, which passes on neither `{name}` nor a type or effect \
             that `{name}` belongs to: write `pub(pkg)` here, and let `{index}` pass it on if others \
             need it"
        )));
    }
    diagnostics
}

/// Whether others find a function by a type or an effect that they can use, whose functions are in
/// the module of the function (EXP-39, EXP-40), or by a trait that it stands beside (TYP-83).
fn is_found(project: &Project<'_>, modules: &Modules, declaration: &Resolved<'_>) -> bool {
    let SignatureKind::Function(function) = &declaration.signature.kind else {
        return false;
    };
    let file = declaration.item.file;
    let has_functions_here = |of: ItemId| {
        let name = project.text(of.name);
        let mut own = modules.of_library_type(of.file, &name);
        let is_for_others = project
            .item(of)
            .is_some_and(|of| of.audience(modules) == Visibility::Public);
        is_for_others && (of.file == file || own.any(|own| own == file))
    };
    let first = function.parameters.first().map(|first| first.ty);
    let of_the_call = first.into_iter().chain([function.result]);
    let mut traits = of_the_call.flat_map(|ty| declaration.signature.bounds_of(ty));
    let mut effects = function.effects.effects.iter();
    let mut types = declaration.signature.named();
    let mut of_types = declaration.signature.effects_of_types();
    types.any(has_functions_here)
        || of_types.any(has_functions_here)
        || traits.any(has_functions_here)
        || effects.any(|used| has_functions_here(used.effect))
        || function.effects.error.is_some()
}
