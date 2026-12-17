//! `handle`, and the clauses in it.
//!
//! A handler is an object with a function for each operation. If calling `resume` is the last thing
//! that a clause does, its function returns the answer. Otherwise it is a generator: `yield` gives
//! the answer, and the runtime continues it when the code in the `handle` is done.

use asterion_core::{Body, Clause, Expr, ExprId, Handler, Return};
use asterion_span::UnorderedSet;

use crate::code::loops::Around;
use crate::code::statements;
use crate::code::statements::{Code, Target};

/// The functions from the runtime that clauses use.
pub(crate) const STOP: &str = "$stop";
pub(crate) const PAUSE: &str = "$pause";

/// Finds the expressions that contain one like this, but not in a closure or another function.
pub(crate) fn containing(body: &Body, is_one: impl Fn(&Expr) -> bool) -> UnorderedSet<ExprId> {
    let mut found = UnorderedSet::default();
    // The parts of an expression come before it.
    for (id, expr) in body.expressions.iter() {
        if is_one(expr) || parts(expr).iter().any(|part| found.contains(part)) {
            found.insert(id);
        }
    }
    found
}

/// The expressions in an expression that belong to the same clause (EFF-14).
fn parts(expr: &Expr) -> Vec<ExprId> {
    match expr {
        Expr::Block { steps, value } => {
            let steps = steps.iter().map(|step| step.value);
            steps.chain([*value]).collect()
        }
        Expr::Match { value, arms } => {
            let arms = arms.iter().flat_map(|arm| [Some(arm.value), arm.condition]);
            arms.flatten().chain([*value]).collect()
        }
        Expr::Apply {
            function,
            arguments,
            ..
        } => arguments.iter().copied().chain([*function]).collect(),
        Expr::Call { arguments, .. }
        | Expr::Perform { arguments, .. }
        | Expr::BuiltIn { arguments, .. } => arguments.to_vec(),
        Expr::Tuple(parts)
        | Expr::Join(parts)
        | Expr::Array {
            elements: parts, ..
        } => parts.to_vec(),
        Expr::Create { fields, .. } => fields.iter().map(|field| field.value).collect(),
        Expr::List { elements, rest, .. } => elements.iter().copied().chain(*rest).collect(),
        Expr::Arithmetic { left, right, .. } | Expr::Compare { left, right, .. } => {
            vec![*left, *right]
        }
        Expr::Wrap { value, .. }
        | Expr::Element { value, .. }
        | Expr::Field { value, .. }
        | Expr::Negate { operand: value, .. }
        | Expr::Not(value)
        | Expr::Text { value, .. }
        | Expr::Resume(value)
        | Expr::Defer(value)
        | Expr::Assign { value, .. }
        | Expr::Loop { body: value, .. }
        | Expr::Return(value)
        | Expr::Panic(value) => vec![*value],
        Expr::Literal(_)
        | Expr::Variable(_)
        | Expr::Function(_)
        | Expr::Value(_)
        | Expr::Break(_)
        | Expr::Continue(_)
        | Expr::Closure { .. }
        | Expr::Handle { .. }
        | Expr::Try { .. } => Vec::new(),
    }
}

impl Code<'_> {
    pub(crate) fn handle(
        &self,
        handlers: &[Handler],
        value: ExprId,
        on_return: Option<Return>,
        depth: usize,
    ) -> String {
        let (space, inside) = (statements::indent(depth), statements::indent(depth + 1));
        let names = handlers
            .iter()
            .map(|handler| self.variable(handler.variable));
        let names = names.collect::<Vec<_>>().join(", ");
        let objects = handlers
            .iter()
            .map(|handler| self.object(handler, depth + 2));
        let objects: String = objects.collect();
        let run = self.arrow(&names, value, depth + 1);
        let finish = on_return.map(|Return { parameter, value }| {
            let finish = self.arrow(self.variable(parameter), value, depth + 1);
            format!("{inside}{finish},\n")
        });
        let finish = finish.unwrap_or_default();
        format!(
            "$.handle(\n{inside}({STOP}, {PAUSE}) => [\n{objects}{inside}],\n{inside}{run},\n\
             {finish}{space})"
        )
    }

    /// A handler as an object.
    fn object(&self, handler: &Handler, depth: usize) -> String {
        let space = statements::indent(depth);
        let clauses = handler.clauses.iter();
        let clauses = clauses.map(|clause| self.clause(clause, depth + 1));
        let clauses: String = clauses.collect();
        format!("{space}{{\n{clauses}{space}}},\n")
    }

    fn clause(&self, clause: &Clause, depth: usize) -> String {
        let space = statements::indent(depth);
        let Clause {
            operation,
            parameters,
            value,
        } = clause;
        let parameters = self.variables(parameters).join(", ");
        // Without brackets, this name would set something else.
        let name = if operation == "__proto__" {
            format!("[\"{operation}\"]")
        } else {
            operation.clone()
        };
        if self.ends_with_resume(*value) {
            let write = || self.statements(*value, Target::Clause, depth + 1);
            let code = self.inside(Around::Inner, write).code;
            return format!("{space}{name}: ({parameters}) => {{\n{code}{space}}},\n");
        }
        let write = || self.statements(*value, Target::Block, depth + 1);
        let code = self.inside(Around::Inner, write).code;
        format!("{space}{name}: {PAUSE}(function* ({parameters}) {{\n{code}{space}}}),\n")
    }

    /// Whether nothing happens after a `resume`.
    fn ends_with_resume(&self, id: ExprId) -> bool {
        let is_free = |id: ExprId| !self.resuming.contains(&id);
        match &self.body.expressions[id] {
            Expr::Block { .. } if self.deferred.get(&id).is_some() => is_free(id),
            Expr::Block { steps, value } => {
                steps.iter().all(|step| is_free(step.value)) && self.ends_with_resume(*value)
            }
            Expr::Match { value, arms } => {
                let is_last = |arm: &asterion_core::Arm| self.ends_with_resume(arm.value);
                is_free(*value) && arms.iter().all(is_last)
            }
            Expr::Resume(value) => is_free(*value),
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Call { .. }
            | Expr::Apply { .. }
            | Expr::Function(_)
            | Expr::Value(_)
            | Expr::Closure { .. }
            | Expr::Tuple(_)
            | Expr::Create { .. }
            | Expr::Array { .. }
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
            | Expr::Defer(_)
            | Expr::Try { .. }
            | Expr::Assign { .. }
            | Expr::Loop { .. }
            | Expr::Break(_)
            | Expr::Continue(_)
            | Expr::Return(_)
            | Expr::Panic(_) => is_free(id),
        }
    }
}
