//! `handle` (section 4 of the effects chapter).

use std::ptr;

use asterion_diag::{Edit, ErrorReported, Fix, Report};
use asterion_resolve::{Clause, EffectRef, Expr, ExprId, Operation, Primitive, ReturnClause};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls;
use crate::code::effects::operations::{Handled, Version};
use crate::code::effects::resume::{Answer, Answered, Impossible, Resume, Stop};
use crate::code::effects::scopes::{Performed, Scope};
use crate::code::effects::tasks::HandledCode;
use crate::found::TypesAt;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Origin, VariableKind};

/// `handle value { clauses }`
#[derive(Clone, Copy)]
pub(crate) struct Handle<'body> {
    pub(crate) id: ExprId,
    pub(crate) value: ExprId,
    pub(crate) clauses: &'body [Clause],
    pub(crate) on_return: Option<ReturnClause>,
}

impl<'body> Handle<'body> {
    pub(crate) fn new(
        id: ExprId,
        value: ExprId,
        clauses: &'body [Clause],
        on_return: Option<ReturnClause>,
    ) -> Self {
        Self {
            id,
            value,
            clauses,
            on_return,
        }
    }
}

/// The clauses for one effect.
struct Group<'body> {
    handled: Handled,
    clauses: Vec<&'body Clause>,
    /// The place of the first one.
    node: NodeId,
}

/// The type of a whole `handle`, as far as it is known.
struct Outcome {
    want: Want,
    /// Whether the code in it never finishes, so that only the clauses can say the type.
    is_open: bool,
}

impl<'program> Checker<'program, '_> {
    /// `?`, `handle`, and `resume`.
    pub(crate) fn with_effects(&mut self, id: ExprId, want: Option<Want>) -> TyId {
        let node = self.node(id);
        let content = &self.body.expressions[id].content;
        if let Expr::Question(value) = content {
            return self.question(id, *value, want);
        }
        if let Expr::Handle {
            value,
            clauses,
            on_return,
        } = content
        {
            return self.handle(Handle::new(id, *value, clauses, *on_return), want);
        }
        self.resume_as_value(node)
    }

    // [EFF-11]
    pub(crate) fn handle(&mut self, handle: Handle<'_>, want: Option<Want>) -> TyId {
        let node = self.node(handle.id);
        let groups = self.groups(handle, node);
        let handled = groups.iter().flatten().map(|group| group.handled);
        self.scopes.push(Scope::Handler {
            performed: Vec::new(),
            handled: handled.collect(),
            is_deferred: false,
            is_clause: false,
        });
        let wanted = want.filter(|_| handle.on_return.is_none());
        let value = self.expr(handle.value, wanted);
        let Some(Scope::Handler { performed, .. }) = self.scopes.pop() else {
            let error = self.broken(node, "a `handle` is lost");
            return self.poison(error);
        };
        self.record_handled_code(handle.id, &performed, groups.as_deref());
        let versions = groups.and_then(|groups| self.versions(&performed, groups));
        let Some(groups) = versions else {
            return self.lost_variable(node);
        };
        for mut performed in performed {
            performed
                .caught
                .extend(groups.iter().filter_map(|group| group.handled.version));
            self.pass_on(performed);
        }
        let outcome = self.outcome(handle, value, want, node);
        for group in &groups {
            self.check_complete(group, node);
            for clause in &group.clauses {
                self.clause(group.handled, clause, outcome.want, node);
            }
        }
        self.record_handled(handle, &groups);
        if outcome.is_open && self.unifier.kind(outcome.want.ty) == Some(VariableKind::Any) {
            let never = self.unifier.types.primitive(Primitive::Never);
            // An unknown type can become any other.
            let _is_possible = self.unifier.unify(outcome.want.ty, never);
        }
        outcome.want.ty
    }

    /// Puts the clauses of each effect together. Returns `None` after an error.
    fn groups<'body>(&mut self, handle: Handle<'body>, node: NodeId) -> Option<Vec<Group<'body>>> {
        let mut groups: Vec<Group<'body>> = Vec::new();
        let mut is_complete = true;
        for clause in handle.clauses {
            let handled = clause.effect.as_ref().map_err(|error| *error);
            let handled = handled.and_then(|effect| self.handled(effect));
            let handled = match handled {
                Ok(handled) => handled,
                Err(error) => {
                    self.error = Some(error);
                    is_complete = false;
                    continue;
                }
            };
            let is_same = |group: &&mut Group<'_>| {
                group.handled.effect == handled.effect && group.handled.version == handled.version
            };
            if let Some(group) = groups.iter_mut().find(is_same) {
                group.clauses.push(clause);
            } else {
                groups.push(Group {
                    handled,
                    clauses: vec![clause],
                    node: clause.node,
                });
            }
        }
        if handle.clauses.is_empty() {
            let message = "this `handle` has no clause for an operation";
            self.fail(SpecRule::EFF_11, node, message);
            return None;
        }
        is_complete.then_some(groups)
    }

    /// The effect of a clause.
    fn handled(&mut self, effect: &EffectRef) -> Result<Handled, ErrorReported> {
        let item = effect.effect;
        let declared = self.context.effect(item);
        let has_parameters = declared.is_some_and(|effect| !effect.signature.generics.is_empty());
        if has_parameters && effect.arguments.is_empty() {
            return Ok(Handled {
                effect: item,
                version: None,
            });
        }
        let version = self.written_effect(effect);
        if let Ty::Error(error) = self.unifier.get(version) {
            return Err(*error);
        }
        Ok(Handled {
            effect: item,
            version: Some(version),
        })
    }

    /// Finds out the type arguments of the effects. Returns `None` after an error.
    fn versions<'body>(
        &mut self,
        performed: &[Performed],
        mut groups: Vec<Group<'body>>,
    ) -> Option<Vec<Group<'body>>> {
        let mut is_complete = true;
        for group in &mut groups {
            let node = group.node;
            match self.version(performed, group.handled) {
                Version::Found(version) => group.handled.version = Some(version),
                Version::Unknown => is_complete = false,
                Version::Several(one, other) => {
                    let (one, other) = self.writer().both(one, other);
                    let message = format!("the code has the effects `{one}` and `{other}`");
                    let report = Report::new(SpecRule::EFF_30, self.place(node), message);
                    let advice = format!("write the one that this clause handles, as in `{one}.`");
                    self.report(report.note(advice));
                    is_complete = false;
                }
                Version::Missing => {
                    let name = match group.handled.version {
                        Some(version) => self.writer().text(version),
                        None => self.text(group.handled.effect.name),
                    };
                    let message = format!(
                        "the code in this `handle` does not use the effect `{name}`, so this \
                         clause never runs"
                    );
                    if self.error.is_none() {
                        self.fail(SpecRule::EFF_30, node, message);
                    }
                    is_complete = false;
                }
            }
        }
        is_complete.then_some(groups)
    }

    /// Finds out the type of the whole `handle` from its code and the `return` clause.
    // [EFF-16]
    fn outcome(
        &mut self,
        handle: Handle<'_>,
        value: TyId,
        want: Option<Want>,
        node: NodeId,
    ) -> Outcome {
        let (id, ty) = match handle.on_return {
            None => (handle.value, value),
            Some(ReturnClause {
                pattern,
                value: result,
            }) => {
                let ty = self.scoped(|checker| {
                    checker.only_pattern(pattern, value);
                    checker.expr(result, want)
                });
                (result, ty)
            }
        };
        if let Some(want) = want.or_else(|| self.same_as(id, ty)) {
            return Outcome {
                want,
                is_open: false,
            };
        }
        let want = Want {
            ty: self
                .unifier
                .variable(VariableKind::Any, Origin::Result, node),
            because: Because::Handled,
        };
        Outcome {
            want,
            is_open: true,
        }
    }

    // [EFF-39]
    fn check_complete(&mut self, group: &Group<'_>, node: NodeId) {
        let effect = group.handled.effect;
        let Some(declared) = self.context.effect(effect) else {
            return;
        };
        let name = self.text(effect.name);
        let mut missing = Vec::new();
        let mut clauses_to_add = Vec::new();
        for operation in declared.operations {
            let clauses = group.clauses.iter();
            let mut clauses = clauses.filter(|clause| clause.operation == operation.name);
            let text = format!("`{name}.{}`", self.text(operation.name));
            if clauses.next().is_none() {
                missing.push(text);
                let parameters = operation.function.parameters.iter();
                let parameters: Vec<_> = parameters.map(|one| self.text(one.name)).collect();
                clauses_to_add.push(format!(
                    "{name}.{}({}) => todo()",
                    self.text(operation.name),
                    parameters.join(", ")
                ));
            } else if let Some(second) = clauses.next() {
                let message = format!("{text} has two clauses");
                self.fail(SpecRule::EFF_39, second.node, message);
            }
        }
        if !missing.is_empty() {
            let message = format!("there is no clause for {}", missing.join(", "));
            let title = match &missing[..] {
                [only] => format!("add a clause for {only}"),
                _ => "add the missing clauses".to_owned(),
            };
            let edit = Edit::Arms {
                location: self.place(node),
                arms: clauses_to_add,
            };
            let fix = Fix::new(title, edit);
            let fix = self.import_of(effect).into_iter().fold(fix, Fix::and);
            let report = Report::new(SpecRule::EFF_39, self.place(node), message);
            self.report(report.fix(fix));
        }
    }

    fn clause(&mut self, handled: Handled, clause: &Clause, want: Want, handle: NodeId) {
        let Some(operation) = self.find_operation(handled.effect, clause) else {
            return;
        };
        let name = operation.name;
        let version = handled.version.map(|version| self.unifier.get(version));
        let arguments = match version {
            Some(Ty::Effect(_, arguments)) => arguments.clone(),
            _ => Box::default(),
        };
        let arguments = self.clause_arguments(handled.effect, operation, &arguments, clause.node);
        let types = self.operation_types(handled.effect, &operation.function, &arguments);
        if types.parameters.len() != clause.parameters.len() {
            self.report_parameters(handled.effect, operation, clause);
            return;
        }
        let is_never = self.unifier.is(types.result, Primitive::Never);
        let resume = if is_never {
            Resume::Impossible(Impossible::Never(name))
        } else {
            Resume::Possible(Answer {
                operation: name,
                value: self.answer(types.result, types.row),
                can_fail: self.can_fail(types.row),
                result: want.ty,
                called: None,
            })
        };
        let answered = Answered {
            result: types.result,
            row: types.row,
        };
        let before = self.unifier.variable_count();
        self.scoped(|checker| {
            let parameters = types.parameters.iter().zip(&types.local);
            for (pattern, (ty, is_local)) in clause.parameters.iter().zip(parameters) {
                checker.only_pattern(*pattern, *ty);
                if *is_local {
                    checker.found.passed.local.insert(*pattern);
                }
            }
            checker.stops.push(Stop {
                want: Want {
                    ty: want.ty,
                    because: Because::Stopped(handle),
                },
                scopes: checker.scopes.len(),
            });
            checker.with_resume(resume, |checker| {
                if is_never {
                    checker.clause_without_answer(handled.effect, clause, want);
                } else {
                    checker.clause_code(handled, clause, &answered, want);
                    checker.check_resumes(handled.effect, clause);
                }
            });
            checker.stops.pop();
        });
        self.check_escape(clause.node, before);
    }

    /// Reports a clause with too many or too few parameters.
    fn report_parameters(&mut self, effect: ItemId, operation: &Operation, clause: &Clause) {
        let (expected, found) = (operation.function.parameters.len(), clause.parameters.len());
        let parameters = calls::count(expected, "parameter");
        let names = operation.function.parameters.iter();
        let names = names.map(|parameter| self.text(parameter.name));
        let names = names.collect::<Vec<_>>().join(", ");
        let name = self.text(operation.name);
        let message = format!("`{name}` has {parameters}, but this clause has {found}");
        let report = Report::new(SpecRule::EFF_11, self.place(clause.node), message);
        let effect = self.text(effect.name);
        self.report(report.note(format!("write `{effect}.{name}({names}) => ...`")));
    }

    fn find_operation(&mut self, effect: ItemId, clause: &Clause) -> Option<&'program Operation> {
        let operations = self.context.effect(effect)?.operations;
        let mut found = operations.iter();
        let found = found.find(|operation| operation.name == clause.operation);
        if found.is_none() {
            let (effect, name) = (self.text(effect.name), self.text(clause.operation));
            let message = format!("the effect `{effect}` has no operation called `{name}`");
            let report = Report::new(SpecRule::EFF_39, self.place(clause.node), message);
            let names = operations.iter().map(|operation| self.text(operation.name));
            let report = asterion_resolve::did_you_mean(report, &name, names);
            self.report(report);
        }
        found
    }

    fn can_fail(&self, row: TyId) -> bool {
        let known = self.unifier.effects(row).known;
        known.iter().any(|effect| self.error_of(*effect).is_some())
    }

    /// The type of the argument of `resume`: a `Result` if the operation can fail.
    // [EFF-44]
    fn answer(&mut self, result: TyId, row: TyId) -> TyId {
        let effects = self.unifier.effects(row);
        let error = effects
            .known
            .iter()
            .find_map(|effect| self.error_of(*effect));
        match (error, self.context.result()) {
            (Some(error), Some(item)) => {
                let ty = Ty::Named(item, Box::new([result, error]));
                self.unifier.types.add(ty)
            }
            (_, _) => result,
        }
    }

    /// Keeps the effects of the handled code for the check of handlers that tasks share.
    fn record_handled_code(
        &mut self,
        id: ExprId,
        performed: &[Performed],
        groups: Option<&[Group<'_>]>,
    ) {
        let waiting = self.context.async_effect();
        let mut groups = groups.into_iter().flatten();
        let handles_async = groups.any(|group| Some(group.handled.effect) == waiting);
        self.found.handlers.push(HandledCode {
            id,
            performed: performed.to_vec(),
            handles_async,
        });
    }

    fn record_handled(&mut self, handle: Handle<'_>, groups: &[Group<'_>]) {
        let mut types = Vec::new();
        for clause in handle.clauses {
            let mut groups = groups.iter();
            let group =
                groups.find(|group| group.clauses.iter().any(|other| ptr::eq(*other, clause)));
            types.extend(group.and_then(|group| group.handled.version));
        }
        self.found.handled.push(TypesAt {
            id: handle.id,
            types: types.into(),
        });
    }
}
