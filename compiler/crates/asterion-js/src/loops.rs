//! Functions that end by calling themselves.

use asterion_core::{Effects, Expr, ExprId, Used};

use crate::code;
use crate::code::{Code, Target};
use crate::effects::calls::HANDLERS;

impl Code<'_> {
    /// All statements. A function that ends by calling itself becomes a loop, so that it needs no
    /// stack (EXP-30).
    pub(crate) fn body(&self, depth: usize) -> String {
        let value = self.body.value;
        if !self.ends_with_itself(value) {
            return self.statements(value, Target::Result, depth);
        }
        let space = code::indent(depth);
        let code = self.statements(value, Target::Result, depth + 1);
        let mut copies = String::new();
        if let Some(changing) = &self.changing {
            for (name, value) in self.kept_inputs().iter().zip(changing) {
                let copy = format!("{}const {name} = {value};\n", code::indent(depth + 1));
                copies.push_str(&copy);
            }
        }
        format!("{space}while (true) {{\n{copies}{code}{space}}}\n")
    }

    /// Whether this is the function that contains the code. Through a trait, it could be another one.
    pub(crate) fn is_itself(&self, used: &Used) -> bool {
        Some(used.function) == self.own && used.member.is_none()
    }

    /// Whether calling the same function again is the last thing that can happen.
    pub(crate) fn ends_with_itself(&self, id: ExprId) -> bool {
        match &self.body.expressions[id] {
            // Deferred code still has to run after the call (EXP-38).
            Expr::Block { value, .. } => {
                self.deferred.get(&id).is_none() && self.ends_with_itself(*value)
            }
            Expr::Match { arms, .. } => arms.iter().any(|arm| self.ends_with_itself(arm.value)),
            Expr::Call { used, .. } => self.is_itself(used),
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Apply { .. }
            | Expr::Function(_)
            | Expr::Closure { .. }
            | Expr::Tuple(_)
            | Expr::Create { .. }
            | Expr::List { .. }
            | Expr::Wrap { .. }
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Compare { .. }
            | Expr::Not(_)
            | Expr::Text { .. }
            | Expr::BuiltIn { .. }
            | Expr::Join(_)
            | Expr::Perform { .. }
            | Expr::Handle { .. }
            | Expr::Resume(_)
            | Expr::Defer(_)
            | Expr::Try { .. }
            | Expr::Panic(_) => false,
        }
    }

    /// Starts the function again with other arguments.
    pub(crate) fn repeat(
        &self,
        hidden: Vec<String>,
        arguments: &[ExprId],
        effects: &Effects,
        depth: usize,
    ) -> String {
        let space = code::indent(depth);
        let mut names = self.inputs();
        let is_same = hidden == self.hidden_parameters;
        let mut values = hidden;
        if is_same {
            names.drain(..values.len());
            values.clear();
        }
        values.extend(arguments.iter().map(|id| self.expr(*id, depth)));
        // With the same types, the next round also has the same handlers.
        if !is_same && !effects.row.is_pure() {
            names.push(HANDLERS);
            values.push(self.handlers(effects));
        }
        let (names, count, values) = (names.join(", "), values.len(), values.join(", "));
        match count {
            0 => format!("{space}continue;\n"),
            1 => format!("{space}{names} = {values};\n{space}continue;\n"),
            _ => format!("{space}[{names}] = [{values}];\n{space}continue;\n"),
        }
    }
}
