//! The entries for fields by their names, as `.title` and `.pool.size` (EXP-67).

use asterion_check::Ty;
use asterion_resolve::{Body, Expr, ExprId, NamedField};
use asterion_span::{NodeId, UnorderedSet};

use crate::project::index::{self, Declared, Spot};

/// The places of the fields in some code. What each one stands for has the same place, and nobody wrote
/// it.
pub(crate) fn nodes(body: &Body) -> UnorderedSet<NodeId> {
    let mut nodes = UnorderedSet::default();
    for (_, expression) in body.expressions.iter() {
        if let Expr::NamedField(_) = expression.content {
            nodes.insert(expression.node);
        }
    }
    nodes
}

/// What each name in a path such as `.pool.` leads to, if the code is not right. Otherwise the code that
/// it stands for says it.
pub(crate) fn unfinished(declared: &Declared<'_>, id: ExprId, field: &NamedField) -> Vec<Spot> {
    let records = declared.checked.and_then(|checked| {
        let ty = *checked.expressions.get(&id)?;
        let is_wrong = matches!(checked.types.get(ty), Ty::Error(_));
        checked.records.get(&id).filter(|_| is_wrong)
    });
    let Some(records) = records else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for (part, ty) in field.parts.iter().zip(records.iter().skip(1)) {
        if let Some(range) = index::range(declared, part.node) {
            let mut found = index::spot(range, None, Some(index::type_text(declared, *ty)), None);
            found.owner = index::owner(declared, *ty);
            entries.push(found);
        }
    }
    entries
}
