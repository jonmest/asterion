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
use crate::effects::waiting::{Mode, ResumeStyle};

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
pub(crate) fn parts(expr: &Expr) -> Vec<ExprId> {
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

/// Whether a `handle` expression runs as a waiting generator and how its clauses are compiled.
#[derive(Clone, Copy)]
struct HandleKind {
    outer: Mode,
    resume: ResumeStyle,
}

fn wrap_handle(call: String, kind: HandleKind) -> String {
    match (kind.resume, kind.outer) {
        (ResumeStyle::Plain, Mode::Plain | Mode::Waiting) => call,
        (ResumeStyle::Tagged, Mode::Waiting) => format!("yield* {call}"),
        (ResumeStyle::Tagged, Mode::Plain) => format!("$.drain({call})"),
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
        let outer = self.mode();
        let handles_async = handlers
            .iter()
            .any(|handler| self.yields.is_async_handler(handler.variable));
        let body_mode = if handles_async { Mode::Waiting } else { outer };
        let body_kind = self.yields.mode_of(value, body_mode);
        let uses_waiting = self
            .yields
            .handle_yields(handlers, value, on_return.as_ref(), outer);
        let kind = HandleKind {
            outer,
            resume: if uses_waiting {
                ResumeStyle::Tagged
            } else {
                ResumeStyle::Plain
            },
        };
        let names = handlers
            .iter()
            .map(|handler| self.variable(handler.variable));
        let names = names.collect::<Vec<_>>().join(", ");
        let objects = handlers
            .iter()
            .map(|handler| self.object(handler, kind, depth + 2));
        let objects: String = objects.collect();
        let run = self.handle_part(&names, value, body_kind, depth + 1);
        let finish = on_return.map(|Return { parameter, value }| {
            let finish_kind = self.yields.mode_of(value, outer);
            let finish = self.handle_part(self.variable(parameter), value, finish_kind, depth + 1);
            format!("{inside}{finish},\n")
        });
        let finish = finish.unwrap_or_default();
        let helper = if uses_waiting {
            "handleWaiting"
        } else {
            "handle"
        };
        let call = format!(
            "$.{helper}(\n{inside}({STOP}, {PAUSE}) => [\n{objects}{inside}],\n{inside}{run},\n\
             {finish}{space})"
        );
        wrap_handle(call, kind)
    }

    fn handle_part(&self, parameters: &str, value: ExprId, mode: Mode, depth: usize) -> String {
        if mode.is_waiting() {
            format!(
                "$.waiting({})",
                self.generator(Around::Inner, parameters, value, depth)
            )
        } else {
            self.arrow(parameters, value, depth)
        }
    }

    /// A handler as an object.
    fn object(&self, handler: &Handler, kind: HandleKind, depth: usize) -> String {
        let space = statements::indent(depth);
        let clauses = handler.clauses.iter();
        let clauses = clauses.map(|clause| self.clause(handler, clause, kind, depth + 1));
        let clauses: String = clauses.collect();
        format!("{space}{{\n{clauses}{space}}},\n")
    }

    fn clause(&self, handler: &Handler, clause: &Clause, kind: HandleKind, depth: usize) -> String {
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
        let clause_yields = self.yields.contains(*value, kind.outer);
        if self.ends_with_resume(*value) {
            let write = || self.statements(*value, Target::Clause, depth + 1);
            if clause_yields {
                let code = self
                    .inside_with(Around::Inner, Mode::Waiting, ResumeStyle::Plain, write)
                    .code;
                let helper = if self.yields.is_async_handler(handler.variable) {
                    "waiting"
                } else {
                    "waitingClause"
                };
                return format!(
                    "{space}{name}: $.{helper}(function* ({parameters}) {{\n{code}{space}}}),\n"
                );
            }
            let code = self
                .inside_with(Around::Inner, Mode::Plain, ResumeStyle::Plain, write)
                .code;
            return format!("{space}{name}: ({parameters}) => {{\n{code}{space}}},\n");
        }
        let mode = if clause_yields {
            Mode::Waiting
        } else {
            Mode::Plain
        };
        let write = || self.statements(*value, Target::Block, depth + 1);
        let code = self
            .inside_with(Around::Inner, mode, kind.resume, write)
            .code;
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
