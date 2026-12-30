//! Text with values in it (EXP-28).

use asterion_core::{Expr, Literal, Ty};
use asterion_diag::ErrorReported;
use asterion_resolve::{ExprId, TextPart};

use crate::code::lowering::Lowering;

impl Lowering<'_, '_> {
    /// `"${a} and ${b}"`
    pub(crate) fn text(&mut self, parts: &[TextPart]) -> Result<Expr, ErrorReported> {
        let mut all = Vec::new();
        for part in parts {
            all.push(match part {
                TextPart::Fixed(text) => {
                    let text = self.code.project.text(*text);
                    self.value(Literal::String(text))
                }
                TextPart::Value(value) => self.expr(*value)?,
            });
        }
        Ok(Expr::Join(all.into()))
    }

    /// A value in `sql"${id}"`, which goes through the function of a trait if the tag says so.
    // [EXP-29]
    pub(crate) fn embedded(&mut self, id: ExprId, value: ExprId) -> Result<Expr, ErrorReported> {
        let value = self.expr(value)?;
        if self.code.checked.functions.get(&id).is_none() {
            return Ok(self.expressions[value].clone());
        }
        Ok(Expr::Call {
            used: self.used_function(id)?,
            arguments: [value].into(),
            effects: self.effects(id)?,
        })
    }

    /// The text of a value. Types that are not built in have a function for it.
    pub(crate) fn display(&mut self, id: ExprId, value: ExprId) -> Result<Expr, ErrorReported> {
        let ty = self.ty_of(value)?;
        let value = self.expr(value)?;
        if let Some(call) = self.operator_call(id, &[value])? {
            return Ok(call);
        }
        match ty {
            Ty::Integer(_) | Ty::Float(_) | Ty::Char | Ty::Bool => Ok(Expr::Text { ty, value }),
            // Text is its own text, and code that never has a value ends before.
            Ty::String | Ty::Never => Ok(self.expressions[value].clone()),
            Ty::Unit
            | Ty::Parameter(_)
            | Ty::Associated(_)
            | Ty::Named { .. }
            | Ty::Array(_)
            | Ty::Tuple(_)
            | Ty::Function { .. }
            | Ty::Row(_)
            | Ty::Effect { .. } => Err(self.broken(self.node(id), "this has no text")),
        }
    }
}
