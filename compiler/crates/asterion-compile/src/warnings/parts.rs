//! What is `pub` in a part of an index, and what no other package can reach (MOD-40).

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::Visibility;
use asterion_spec::SpecRule;

use crate::project::checking::Known;
use crate::project::{Project, Resolved};
use crate::warnings::unreached;

/// Warns about the declarations with `pub` in the parts of an index that others cannot import, and that
/// do not come with a type or an effect which the index passes on.
pub(crate) fn warnings(
    project: &Project<'_>,
    known: &Known<'_>,
    own: &[Resolved<'_>],
) -> Diagnostics {
    let modules = known.program.modules;
    let mut diagnostics = Diagnostics::default();
    for declaration in own {
        let id = declaration.item;
        let Some(index) = modules.index_of(id.file) else {
            continue;
        };
        let Some(item) = project.item(id) else {
            continue;
        };
        let beside = project.file(id.file);
        let is_open = item.visibility == Visibility::Public && item.has_own_name();
        if !is_open
            || item.written_for.is_some()
            || !unreached::is_looked_at(project, beside)
            || asterion_resolve::comes_with(id, &beside.tree.items, modules, known.signatures)
                .is_some()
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
            "other packages import from `{index}`, which does not export `{name}`: write \
             `pub(pkg)` here, or add `{name}` to a `pub import` in `{index}` (`{part}` itself \
             cannot be imported by them)"
        )));
    }
    diagnostics
}
