//! The texts of row variables, for the functions that need them while the program runs (EFF-30).

use asterion_core::{Body, Expr, Ty, Used};
use asterion_span::ItemId;

use crate::effects::keys::texts::Texts;

impl Texts {
    /// Adds the row variables whose text a function needs, and says whether something is new.
    pub(super) fn add_rows(&mut self, function: ItemId, needed: &[usize]) -> bool {
        let mut all = self.rows_of(function).to_vec();
        let count = all.len();
        all.extend_from_slice(needed);
        all.sort_unstable();
        all.dedup();
        let is_changed = all.len() > count;
        self.rows.insert(function, all);
        is_changed
    }

    /// The positions of the row variables of a function whose text it gets, in their order.
    pub(crate) fn rows_of(&self, function: ItemId) -> &[usize] {
        self.rows.get(&function).map_or(&[], Vec::as_slice)
    }

    /// Whether code needs the text of the row that the row variable with this name stands for:
    /// a key of its own has the row inside, or it passes the row on to a function that needs it.
    pub(super) fn needs_row(&self, body: &Body, name: &str) -> bool {
        body.expressions
            .iter()
            .any(|(_, expression)| match expression {
                Expr::Call { used, effects, .. } => {
                    self.passes_row_on(used, name) || in_arguments(&effects.row, name)
                }
                Expr::Function(used) => self.passes_row_on(used, name),
                Expr::Apply { effects, .. }
                | Expr::BuiltIn { effects, .. }
                | Expr::Perform { effects, .. } => in_arguments(&effects.row, name),
                Expr::Closure { effects, .. } => in_arguments(effects, name),
                Expr::Handle { handlers, .. } => handlers
                    .iter()
                    .any(|handler| in_arguments(&body.variables[handler.variable].ty, name)),
                Expr::Literal(_)
                | Expr::Variable(_)
                | Expr::Value(_)
                | Expr::Break(_)
                | Expr::Continue(_)
                | Expr::Block { .. }
                | Expr::Match { .. }
                | Expr::Wrap { .. }
                | Expr::Element { .. }
                | Expr::Field { .. }
                | Expr::Text { .. }
                | Expr::Resume(_)
                | Expr::Defer { .. }
                | Expr::Try { .. }
                | Expr::Assign { .. }
                | Expr::Return(_)
                | Expr::Panic(_)
                | Expr::Not(_)
                | Expr::Loop { .. }
                | Expr::Negate { .. }
                | Expr::Tuple(_)
                | Expr::Join(_)
                | Expr::Array { .. }
                | Expr::List { .. }
                | Expr::Create { .. }
                | Expr::Arithmetic { .. }
                | Expr::Compare { .. } => false,
            })
    }

    /// Whether a use of a function passes a type with the row variable inside for one of the type
    /// parameters whose text the function needs, or a row with it for one of its row variables
    /// whose text it needs.
    pub(super) fn passes_row_on(&self, used: &Used, name: &str) -> bool {
        let texts = self.of(used.function).iter();
        let mut texts = texts.filter_map(|position| used.types.get(*position));
        let rows = self.rows_of(used.function).iter();
        let mut rows = rows.filter_map(|position| used.types.get(*position));
        texts.any(|ty| !matches!(ty, Ty::Row(_)) && has_row(ty, name))
            || rows.any(|ty| has_row(ty, name))
    }
}

/// Whether a row has the row variable with this name.
pub(super) fn has_row_variable(row: &Ty, name: &str) -> bool {
    let Ty::Row(effects) = row else {
        return false;
    };
    effects
        .iter()
        .any(|effect| matches!(effect, Ty::Parameter(other) if other == name))
}

/// Whether the row variable with this name is inside the type of an effect of a row, as in
/// `Keep[Job[E]]`, rather than one of the row itself.
fn in_arguments(row: &Ty, name: &str) -> bool {
    let Ty::Row(effects) = row else {
        return false;
    };
    let mut named = effects
        .iter()
        .filter(|effect| !matches!(effect, Ty::Parameter(_)));
    named.any(|effect| effect.parts().any(|part| has_row(part, name)))
}

/// Whether a type has a row with the row variable with this name somewhere inside.
fn has_row(ty: &Ty, name: &str) -> bool {
    has_row_variable(ty, name) || ty.parts().any(|part| has_row(part, name))
}

/// The rows of effects that the code of a function mentions.
pub(super) fn rows(body: &Body) -> Vec<&Ty> {
    let mut rows = Vec::new();
    for (_, expression) in body.expressions.iter() {
        match expression {
            Expr::Call { effects, .. }
            | Expr::Apply { effects, .. }
            | Expr::BuiltIn { effects, .. }
            | Expr::Perform { effects, .. } => rows.push(&effects.row),
            Expr::Closure { effects, .. } => rows.push(effects),
            Expr::Handle { handlers, .. } => {
                rows.extend(
                    handlers
                        .iter()
                        .map(|handler| &body.variables[handler.variable].ty),
                );
            }
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Value(_)
            | Expr::Function(_)
            | Expr::Break(_)
            | Expr::Continue(_)
            | Expr::Block { .. }
            | Expr::Match { .. }
            | Expr::Wrap { .. }
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Text { .. }
            | Expr::Resume(_)
            | Expr::Defer { .. }
            | Expr::Try { .. }
            | Expr::Assign { .. }
            | Expr::Return(_)
            | Expr::Panic(_)
            | Expr::Not(_)
            | Expr::Loop { .. }
            | Expr::Negate { .. }
            | Expr::Tuple(_)
            | Expr::Join(_)
            | Expr::Array { .. }
            | Expr::List { .. }
            | Expr::Create { .. }
            | Expr::Arithmetic { .. }
            | Expr::Compare { .. } => {}
        }
    }
    rows
}

/// Whether a type mentions a type that an implementation chooses, such as `C.Item`.
pub(super) fn has_associated(ty: &Ty) -> bool {
    matches!(ty, Ty::Associated(_)) || ty.parts().any(has_associated)
}
