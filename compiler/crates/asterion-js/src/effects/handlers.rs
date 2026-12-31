//! `handle`, and the clauses in it.
//!
//! A handler is an object with a function for each operation. If calling `resume` is the last thing
//! that a clause does, its function returns the answer. Otherwise it is a generator: `yield` gives
//! the answer, and the runtime continues it when the code in the `handle` is done.

use asterion_core::{Body, Clause, Expr, ExprId, Handler, Return, Ty};
use asterion_span::ItemId;
use asterion_span::{UnorderedMap, UnorderedSet};

use crate::code::loops::{Around, FrameState};
use crate::code::statements;
use crate::code::statements::{Code, Target};
use crate::effects::calls::InnerFunction;
use crate::effects::waiting::{Branch, Mode, ResumeStyle, WaitEnv};
use crate::keys;
use crate::names::Names;

/// The functions from the runtime that clauses use.
pub(crate) const STOP: &str = "$stop";
pub(crate) const PAUSE: &str = "$pause";

/// Names the evidence that the clauses of operations with type parameters get (EFF-02). Its
/// positions come after those of the function.
pub(crate) fn name_clause_evidence(body: &Body, evidence: &mut Vec<String>, names: &mut Names) {
    for (_, expr) in body.expressions.iter() {
        let Expr::Handle { handlers, .. } = expr else {
            continue;
        };
        let clauses = handlers.iter().flat_map(|handler| &handler.clauses);
        let positions = clauses.flat_map(|clause| &clause.evidence);
        for position in positions {
            if evidence.len() <= *position {
                evidence.resize(*position + 1, "undefined".to_owned());
            }
            if let Some(name) = evidence.get_mut(*position) {
                *name = names.unique("evidence");
            }
        }
    }
}

/// Finds the expressions that contain one like this, but not in a closure or another function.
pub(crate) fn containing(body: &Body, is_one: impl Fn(&Expr) -> bool) -> UnorderedSet<ExprId> {
    // A part can stand after what contains it: passes over Core put new expressions at the end.
    let mut around: UnorderedMap<ExprId, Vec<ExprId>> = UnorderedMap::default();
    let mut left = Vec::new();
    for (id, expr) in body.expressions.iter() {
        for part in parts(expr) {
            around.or_default(part).push(id);
        }
        if is_one(expr) {
            left.push(id);
        }
    }
    let mut found = UnorderedSet::default();
    while let Some(id) = left.pop() {
        if found.insert(id) {
            left.extend(around.get(&id).into_iter().flatten());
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
        | Expr::Defer { value, .. }
        | Expr::Assign { value, .. }
        | Expr::Loop { body: value, .. }
        | Expr::Return(value)
        | Expr::Panic(value)
        | Expr::Try { value, .. } => vec![*value],
        Expr::Handle {
            value, on_return, ..
        } => on_return
            .iter()
            .map(|ret| ret.value)
            .chain([*value])
            .collect(),
        Expr::Literal(_)
        | Expr::Variable(_)
        | Expr::Function(_)
        | Expr::Value(_)
        | Expr::Break(_)
        | Expr::Continue(_)
        | Expr::Closure { .. } => Vec::new(),
    }
}

/// Whether a `handle` expression runs as a waiting generator and how its clauses are compiled.
#[derive(Clone, Copy)]
struct HandleKind {
    outer: Mode,
    branch: Branch,
    resume: ResumeStyle,
    through: bool,
}

fn wrap_handle(call: String, kind: HandleKind) -> String {
    if kind.through {
        return format!("yield* {call}");
    }
    match (kind.resume, kind.outer) {
        (ResumeStyle::Plain, Mode::Plain | Mode::Waiting) => call,
        (ResumeStyle::Tagged, Mode::Waiting) => format!("yield* {call}"),
        (ResumeStyle::Tagged, Mode::Plain) => format!("$.drain({call})"),
    }
}

impl Code<'_> {
    pub(crate) fn handle(&self, id: ExprId, depth: usize) -> String {
        let Expr::Handle {
            handlers,
            value,
            on_return,
            ..
        } = &self.body.expressions[id]
        else {
            return String::new();
        };
        let (value, on_return) = (*value, *on_return);
        let (space, inside) = (statements::indent(depth), statements::indent(depth + 1));
        let branch = self.branch();
        let through = self.resuming.contains(&id);
        let uses_waiting = self.yields.handle_uses_waiting(id, branch) || through;
        let kind = HandleKind {
            outer: self.mode(),
            branch,
            resume: if uses_waiting {
                ResumeStyle::Tagged
            } else {
                ResumeStyle::Plain
            },
            through,
        };
        let names = handlers
            .iter()
            .map(|handler| self.variable(handler.variable));
        let names = names.collect::<Vec<_>>().join(", ");
        let objects = handlers
            .iter()
            .map(|handler| self.object(handler, kind, depth + 2));
        let objects: String = objects.collect();
        let body_env = self.handle_body_env(handlers, branch);
        let run_part = InnerFunction {
            parameters: &names,
            value,
            depth: depth + 1,
        };
        let run = self.handle_part(run_part, self.yields.mode_of(value, branch), body_env);
        let finish = on_return.map(|Return { parameter, value }| {
            let part = InnerFunction {
                parameters: self.variable(parameter),
                value,
                depth: depth + 1,
            };
            let finish = self.handle_part(part, self.yields.mode_of(value, branch), self.env());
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

    fn handle_body_env(&self, handlers: &[Handler], branch: Branch) -> WaitEnv {
        let mut body_env = self.env();
        for handler in handlers {
            if self.yields.is_waiting_handler(handler.variable, branch) {
                body_env.add_waiting_handler(handler.variable);
            }
        }
        body_env
    }

    fn handle_part(&self, part: InnerFunction<'_>, mode: Mode, env: WaitEnv) -> String {
        let through = self.resuming.contains(&part.value);
        let state = FrameState {
            around: Around::Inner,
            mode,
            resume: self.resume_style(),
            env,
        };
        if mode.is_waiting() || through {
            format!("$.waiting({})", self.generator_in(state, part))
        } else {
            self.arrow_in(state, part)
        }
    }

    /// A handler as an object.
    fn object(&self, handler: &Handler, kind: HandleKind, depth: usize) -> String {
        let space = statements::indent(depth);
        let effect = &self.body.variables[handler.variable].ty;
        let effect = if let Ty::Effect { id, name, .. } = effect {
            Some((*id, name.as_str()))
        } else {
            None
        };
        let clauses = handler.clauses.iter();
        let clauses = clauses.map(|clause| self.clause(clause, effect, kind, depth + 1));
        let clauses: String = clauses.collect();
        format!("{space}{{\n{clauses}{space}}},\n")
    }

    fn clause(
        &self,
        clause: &Clause,
        effect: Option<(ItemId, &str)>,
        kind: HandleKind,
        depth: usize,
    ) -> String {
        let space = statements::indent(depth);
        let Clause {
            operation,
            evidence,
            parameters,
            value,
            ..
        } = clause;
        let texts = self.clause_texts(clause, effect.map(|(id, _)| id));
        let evidence = evidence
            .iter()
            .map(|position| self.evidence_name(*position).to_owned());
        let parameters = self.variables(parameters).into_iter().map(str::to_owned);
        let parameters = texts.into_iter().chain(evidence).chain(parameters);
        let parameters = parameters.collect::<Vec<_>>().join(", ");
        // Without brackets, this name would set something else.
        let name = if operation == "__proto__" {
            format!("[\"{operation}\"]")
        } else {
            operation.clone()
        };
        let clause_yields = self.yields.contains(*value, kind.branch);
        if self.ends_with_resume(*value) {
            let write = || self.statements(*value, Target::Clause, depth + 1);
            if clause_yields {
                let code = self
                    .inside_with(Around::Inner, Mode::Waiting, ResumeStyle::Plain, write)
                    .code;
                return format!(
                    "{space}{name}: $.waiting(function* ({parameters}) {{\n{code}{space}}}),\n"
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
        let generator = format!("function* ({parameters}) {{\n{code}{space}}}");
        // For the message if it is called too often.
        let effect = effect.map_or("", |(_, name)| name);
        let operation = format!("\"{effect}.{operation}\"");
        if clause_yields {
            format!("{space}{name}: {PAUSE}($.waiting({generator}), {operation}),\n")
        } else {
            format!("{space}{name}: {PAUSE}({generator}, {operation}),\n")
        }
    }

    /// The parameters for the text of the type parameters of the operation that its code needs.
    fn clause_texts(&self, clause: &Clause, effect: Option<ItemId>) -> Vec<String> {
        let Some(effect) = effect else {
            return Vec::new();
        };
        let names = &clause.type_parameters;
        let positions = self
            .shared
            .hidden
            .of_operation(effect, &clause.operation)
            .iter();
        let names = positions.filter_map(|position| names.get(*position));
        names.map(|name| keys::parameter(name)).collect()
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
            | Expr::Defer { .. }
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
