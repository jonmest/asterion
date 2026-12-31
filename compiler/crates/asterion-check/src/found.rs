//! What is found out while the code of a declaration is checked.

use std::mem;

use asterion_diag::{ErrorReported, Report};
use asterion_resolve::{DefaultValue, Expr, ExprId, LocalId, PatternId, SignatureKind};
use asterion_span::{ItemId, NodeId, Symbol, UnorderedMap, UnorderedSet};
use asterion_spec::SpecRule;

use crate::checked::{
    Checked, ClauseFixing, ConstantUse, Creator, Defaulted, Evidence, Failure, Performed, Placed,
    Unfinished, Use,
};
use crate::checker::Checker;
use crate::code::effects;
use crate::code::effects::failures::Nested;
use crate::code::effects::failures::streams::Through;
use crate::code::effects::missing::Missing;
use crate::code::effects::resume::Answering;
use crate::code::effects::sources::InClosure;
use crate::code::effects::tasks::HandledCode;
use crate::program::start;
use crate::traits::search::Search;
use crate::types::mismatch::FixedNumber;
use crate::types::ty::{Ty, TyId, Types};
use crate::types::unify::Mismatch;
use crate::types::written::WithBounds;

/// A type that belongs to an expression, besides its own type.
pub(crate) struct TypeAt {
    pub(crate) id: ExprId,
    pub(crate) ty: TyId,
}

/// A function that an expression refers to.
pub(crate) struct UseAt {
    pub(crate) id: ExprId,
    pub(crate) used: Use,
}

/// A call of `assert` or `panic` from the prelude (MOD-23, MODE-26).
pub(crate) struct PlacedAt {
    pub(crate) id: ExprId,
    pub(crate) placed: Placed,
}

/// The parameters that a call leaves out, with their default values (EXP-08).
pub(crate) struct DefaultsAt {
    pub(crate) call: ExprId,
    pub(crate) defaulted: Box<[Defaulted]>,
}

/// An operation with type parameters of its own, where it is used (EFF-02).
pub(crate) struct OperationUse {
    pub(crate) id: ExprId,
    pub(crate) effect: ItemId,
    pub(crate) name: Symbol,
    /// What the type parameters of the effect and of the operation stand for, by their positions.
    pub(crate) arguments: Box<[TyId]>,
    /// The position of the first type parameter of the operation itself.
    pub(crate) first: usize,
    /// How they implement what the operation needs, once that is found out.
    pub(crate) evidence: Box<[Evidence]>,
    pub(crate) node: NodeId,
}

/// A call of a function whose effects end in a variable for more.
pub(crate) struct OpenCall {
    pub(crate) id: ExprId,
    pub(crate) row: TyId,
    pub(crate) name: Option<Symbol>,
    /// The failures that are in the `Result` that it gives.
    pub(crate) failures: Vec<TyId>,
    pub(crate) kind: OpenKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpenKind {
    /// A call that gives a `Result`, or that nobody expected to fail.
    Kept,
    /// A call whose failures all go on.
    PassedOn,
    /// The stream that a loop goes through (EXP-60).
    Stream,
}

/// A call that can fail in several ways.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Several {
    /// What its function gives.
    pub(crate) given: TyId,
    /// The first of its failures.
    pub(crate) first: TyId,
}

/// Several types that belong to an expression.
pub(crate) struct TypesAt {
    pub(crate) id: ExprId,
    pub(crate) types: Box<[TyId]>,
}

/// What was found out so far. The types can still contain variables.
#[derive(Default)]
pub(crate) struct Found {
    expressions: Vec<(ExprId, TyId)>,
    patterns: Vec<(PatternId, TyId)>,
    pub(crate) locals: UnorderedMap<LocalId, TyId>,
    pub(crate) created: UnorderedMap<ExprId, Creator>,
    pub(crate) expected: UnorderedMap<PatternId, Creator>,
    pub(crate) functions: Vec<UseAt>,
    pub(crate) operations: Vec<OperationUse>,
    pub(crate) placed: Vec<PlacedAt>,
    /// The same for the sides of `&&` in a call of `assert` after the first one.
    pub(crate) sides: Vec<PlacedAt>,
    /// The types and effects with bounds that the code names or creates values of (TYP-20).
    pub(crate) named: Vec<WithBounds>,
    pub(crate) arguments: UnorderedMap<ExprId, Box<[usize]>>,
    /// The parameters that calls leave out, with their default values (EXP-08).
    pub(crate) defaults: Vec<DefaultsAt>,
    pub(crate) effects: Vec<TypeAt>,
    pub(crate) caught: Vec<TypeAt>,
    /// For each `for`, the type of what gives the next element.
    pub(crate) rounds: Vec<TypeAt>,
    /// For each `for` through a stream, the function that closes it (EXP-61).
    pub(crate) closing: UnorderedMap<ExprId, ItemId>,
    /// What the `for` goes through whose items are checked now (EXP-60).
    pub(crate) through: Option<Through>,
    /// For each `handle`, the effect of each clause.
    pub(crate) handled: Vec<TypesAt>,
    /// For each `handle`, the effects of the code that it handles (EFF-33).
    pub(crate) handlers: Vec<HandledCode>,
    /// What the code of closures performs, for the places in messages about it.
    pub(crate) in_closures: Vec<InClosure>,
    /// What the code of a `main` that leaves out its effects performs (PRG-78).
    pub(crate) of_main: Vec<effects::scopes::Performed>,
    /// The effects that the function has and its signature does not say, for one message at the end.
    pub(crate) missing: Vec<Missing>,
    /// The clauses whose failures go to whoever called their operations (EFF-12).
    pub(crate) answering: Vec<Answering>,
    /// For the code of each clause that answers, the type of the answer, that of the `handle`, and the failure that
    /// the operation can have.
    pub(crate) answers: Vec<TypesAt>,
    /// The calls with a `?` after them (EFF-18).
    pub(crate) marked: UnorderedSet<ExprId>,
    /// Those of them, and others without a `Result`, whose failures go on.
    pub(crate) passing: UnorderedSet<ExprId>,
    /// The calls that give a `Result`, because their functions can fail (EFF-19).
    pub(crate) kept: UnorderedSet<ExprId>,
    /// The calls with a `?` that can fail in several ways (EFF-50).
    pub(crate) several: UnorderedMap<ExprId, Several>,
    /// The calls and other `Result`s of which it was reported that the value in the `Result` is needed.
    pub(crate) forgotten: UnorderedSet<ExprId>,
    /// The calls that give a `Result` in a `Result` (EFF-52).
    pub(crate) nested: Vec<Nested>,
    /// The code that goes where a `Result` with any value fits.
    pub(crate) hidden: UnorderedSet<ExprId>,
    /// The calls whose functions could still get more effects from the code after them.
    pub(crate) open_calls: Vec<OpenCall>,
    /// Functions, and the types that are expected of them.
    pub(crate) wanted: Vec<TypeAt>,
    /// The fields such as `.pool.size`, with the record of each name in them (EXP-67).
    pub(crate) records: Vec<TypesAt>,
    /// The effects of the declaration.
    pub(crate) row: Option<TyId>,
    pub(crate) passed: Passed,
    /// The calls of `echo` at the end of a block without a value (PRG-77).
    pub(crate) dropped: Vec<ExprId>,
    /// The tasks at the end of code without a value (EXP-63).
    pub(crate) alone: Vec<ExprId>,
    /// Where the code uses `echo` and `todo` (PRG-77).
    pub(crate) unfinished: Vec<Unfinished>,
    /// Where the types of numbers without a suffix were decided.
    pub(crate) numbers: Vec<FixedNumber>,
}

/// Where values are passed, for the check of what may be kept (MODE-05).
#[derive(Default)]
pub(crate) struct Passed {
    /// The arguments for parameters that may keep them.
    pub(crate) kept: UnorderedSet<ExprId>,
    /// The task arguments passed to `scope.spawn` (EFF-31).
    pub(crate) tasks: UnorderedSet<ExprId>,
    /// The values in a text with a function before it that go into the array as they are.
    pub(crate) stored: UnorderedSet<ExprId>,
    /// The operators that call a function of a trait which gives back a value of the type of its
    /// operands, as `a + b` does for a type of the program. Such a function could give back an
    /// operand itself.
    pub(crate) gives_back: UnorderedSet<ExprId>,
    /// The parameters of closures and of the clauses of `handle` that are `local`.
    pub(crate) local: UnorderedSet<PatternId>,
    /// The parameters of the declaration that are `local`.
    pub(crate) parameters: Vec<LocalId>,
    /// Those of them that are `local` only because the trait of the implementation does not keep
    /// the argument (MODE-17).
    pub(crate) from_trait: Vec<LocalId>,
}

impl Found {
    /// The type of an expression that was checked recently.
    pub(crate) fn type_of(&self, id: ExprId) -> Option<TyId> {
        let mut latest = self.expressions.iter().rev();
        latest.find(|(other, _)| *other == id).map(|(_, ty)| *ty)
    }
}

impl Checker<'_, '_> {
    pub(crate) fn record_expr(&mut self, id: ExprId, ty: TyId) {
        self.found.expressions.push((id, ty));
    }

    pub(crate) fn record_function(&mut self, id: ExprId, used: Use) {
        self.found.functions.push(UseAt { id, used });
    }

    pub(crate) fn record_pattern(&mut self, id: PatternId, ty: TyId) {
        self.found.patterns.push((id, ty));
    }

    /// Everything that was found out, with complete types.
    pub(crate) fn collect(&mut self) -> Checked {
        let mut checked = Checked::default();
        let mut found = mem::take(&mut self.found);
        let mut done = UnorderedMap::default();
        for (id, ty) in mem::take(&mut found.expressions) {
            let node = self.node(id);
            let ty = self.finish_type(ty, &mut checked.types, &mut done, node);
            checked.expressions.insert(id, ty);
        }
        for (id, ty) in mem::take(&mut found.patterns) {
            let node = self.body.patterns[id].node;
            let ty = self.finish_type(ty, &mut checked.types, &mut done, node);
            checked.patterns.insert(id, ty);
        }
        for (id, local) in self.body.locals.iter() {
            if let Some(ty) = found.locals.get(&id) {
                let ty = self.finish_type(*ty, &mut checked.types, &mut done, local.node);
                checked.locals.insert(id, ty);
            }
        }
        for UseAt { id, mut used } in mem::take(&mut found.functions) {
            self.finish_use(&mut used, &mut checked.types, &mut done);
            checked.functions.insert(id, used.clone());
            checked.uses.push(used);
        }
        let (placed, sides) = (mem::take(&mut found.placed), mem::take(&mut found.sides));
        for (all, is_side) in [(placed, false), (sides, true)] {
            for PlacedAt { id, mut placed } in all {
                self.finish_use(placed.function_mut(), &mut checked.types, &mut done);
                checked.uses.push(placed.function().clone());
                let known = if is_side {
                    &mut checked.sides
                } else {
                    &mut checked.placed
                };
                known.insert(id, placed);
            }
        }
        for used in mem::take(&mut found.operations) {
            let (id, performed) = self.finish_operation(used, &mut checked.types, &mut done);
            checked.performed.insert(id, performed);
        }
        checked.clause_types.clone_from(&self.clause_types);
        self.collect_clause_fixed(&mut checked, &mut done);
        self.collect_effects(&found, &mut checked, &mut done);
        self.collect_failures(found.row, &mut checked, &mut done);
        for (_, expr) in self.body.expressions.iter() {
            if let Expr::Const(item) = expr.content {
                let node = expr.node;
                checked.constants.push(ConstantUse { item, node });
            }
        }
        self.collect_defaults(&mut found, &mut checked, &mut done);
        checked.dropped = found.dropped;
        checked.alone = found.alone;
        checked.unfinished = found.unfinished;
        checked.created = found.created;
        checked.closing = found.closing;
        checked.expected = found.expected;
        checked.arguments = found.arguments;
        checked
    }

    /// The types that the bounds of the type parameters of clauses fix, with complete types
    /// (EFF-02).
    fn collect_clause_fixed(&mut self, checked: &mut Checked, done: &mut UnorderedMap<TyId, TyId>) {
        for fixed in mem::take(&mut self.unifier.fixed) {
            let node = self.clause_types.iter().find(|own| {
                (own.first..own.first + own.generics.len()).contains(&fixed.parameter.position())
            });
            let node = node.map_or(NodeId::ROOT, |own| own.node);
            let of = checked.types.add(Ty::Param(fixed.parameter));
            let ty = self.finish_type(fixed.ty, &mut checked.types, done, node);
            checked.clause_fixed.push(ClauseFixing {
                of,
                parameter: fixed.parameter,
                by: fixed.by,
                name: fixed.name,
                ty,
            });
        }
    }

    /// The default values that calls give, with their types (EXP-08).
    fn collect_defaults(
        &mut self,
        found: &mut Found,
        checked: &mut Checked,
        done: &mut UnorderedMap<TyId, TyId>,
    ) {
        for DefaultsAt {
            call,
            mut defaulted,
        } in mem::take(&mut found.defaults)
        {
            let node = self.node(call);
            for default in &mut defaulted {
                default.ty = self.finish_type(default.ty, &mut checked.types, done, node);
                let values = default.values;
                default.values =
                    values.map(|values| self.finish_type(values, &mut checked.types, done, node));
                if let DefaultValue::Constant(item) = default.value {
                    checked.constants.push(ConstantUse { item, node });
                } else if let DefaultValue::Tagged { tag, .. } = default.value {
                    checked.uses.push(Use {
                        item: tag,
                        arguments: Box::default(),
                        evidence: Box::default(),
                        node,
                    });
                }
            }
            checked.defaults.insert(call, defaulted);
        }
    }

    /// The types of an operation with type parameters of its own, where it is used (EFF-02).
    fn finish_operation(
        &mut self,
        used: OperationUse,
        types: &mut Types,
        done: &mut UnorderedMap<TyId, TyId>,
    ) -> (ExprId, Performed) {
        let OperationUse {
            id,
            mut evidence,
            node,
            ..
        } = used;
        let own = used.arguments.iter().skip(used.first);
        let arguments = own.map(|ty| self.finish_type(*ty, types, done, node));
        let arguments = arguments.collect();
        for evidence in &mut evidence {
            self.finish_evidence(evidence, types, done, node);
        }
        let performed = Performed {
            arguments,
            evidence,
        };
        (id, performed)
    }

    fn finish_evidence(
        &mut self,
        evidence: &mut Evidence,
        types: &mut Types,
        done: &mut UnorderedMap<TyId, TyId>,
        node: NodeId,
    ) {
        let Evidence::Implementation {
            arguments,
            evidence,
            ..
        } = evidence
        else {
            return;
        };
        for argument in arguments {
            *argument = self.finish_type(*argument, types, done, node);
        }
        for evidence in evidence {
            self.finish_evidence(evidence, types, done, node);
        }
    }

    fn collect_effects(
        &mut self,
        found: &Found,
        checked: &mut Checked,
        done: &mut UnorderedMap<TyId, TyId>,
    ) {
        for TypeAt { id, ty: row } in &found.effects {
            let node = self.node(*id);
            let row = self.finish_type(*row, &mut checked.types, done, node);
            checked.effects.insert(*id, row);
        }
        for TypeAt { id, ty: effect } in &found.caught {
            let node = self.node(*id);
            let effect = self.finish_type(*effect, &mut checked.types, done, node);
            checked.caught.insert(*id, effect);
        }
        for TypeAt { id, ty } in &found.rounds {
            let node = self.node(*id);
            let ty = self.finish_type(*ty, &mut checked.types, done, node);
            checked.rounds.insert(*id, ty);
        }
        for TypesAt { id, types } in found.handled.iter().chain(&found.answers) {
            let node = self.node(*id);
            let mut types = types.clone();
            for ty in &mut types {
                *ty = self.finish_type(*ty, &mut checked.types, done, node);
            }
            checked.handled.insert(*id, types);
        }
        for TypesAt { id, types } in &found.records {
            let node = self.node(*id);
            let mut types = types.clone();
            for ty in &mut types {
                *ty = self.finish_type(*ty, &mut checked.types, done, node);
            }
            checked.records.insert(*id, types);
        }
        for TypeAt { id, ty: wanted } in &found.wanted {
            let node = self.node(*id);
            let wanted = self.finish_type(*wanted, &mut checked.types, done, node);
            let found = checked.expressions.get(id);
            if found.is_some_and(|found| checked.types.is_widened(*found, wanted)) {
                checked.widened.insert(*id, wanted);
            }
        }
        if let Some(row) = found.row {
            let row = self.finish_type(row, &mut checked.types, done, NodeId::ROOT);
            checked.row = Some(row);
        }
    }

    /// The failures that can end a test, with the functions that write them as text (MOD-23).
    fn collect_failures(
        &mut self,
        row: Option<TyId>,
        checked: &mut Checked,
        done: &mut UnorderedMap<TyId, TyId>,
    ) {
        let Some(row) = row.filter(|_| self.signature.kind == SignatureKind::Test) else {
            return;
        };
        let functions = [("Debug", "debug"), ("Display", "display")];
        let functions = functions.map(|(of, name)| self.context.function_in_prelude(of, name));
        for effect in self.unifier.effects(row).known {
            let Some(error) = self.error_of(effect) else {
                continue;
            };
            let mut search = Search::new(self.context, self.signature, &mut self.unifier);
            let mut functions = functions.iter().flatten();
            let text =
                functions.find_map(|item| start::text_of(&self.context, &mut search, error, *item));
            let Some(mut text) = text else {
                continue;
            };
            self.finish_use(&mut text, &mut checked.types, done);
            let effect = self.finish_type(effect, &mut checked.types, done, NodeId::ROOT);
            checked.uses.push(text.clone());
            checked.failures.push(Failure { effect, text });
        }
    }

    /// The types of a function that is used.
    fn finish_use(
        &mut self,
        used: &mut Use,
        types: &mut Types,
        done: &mut UnorderedMap<TyId, TyId>,
    ) {
        for argument in &mut used.arguments {
            *argument = self.finish_type(*argument, types, done, used.node);
        }
        for evidence in &mut used.evidence {
            self.finish_evidence(evidence, types, done, used.node);
        }
    }

    pub(crate) fn finish_type(
        &mut self,
        ty: TyId,
        types: &mut Types,
        done: &mut UnorderedMap<TyId, TyId>,
        node: NodeId,
    ) -> TyId {
        match self.unifier.finish(ty, types, done, 0) {
            Ok(ty) => ty,
            Err(mismatch) => {
                let error = self.error;
                let error = error.unwrap_or_else(|| self.too_large(mismatch, node));
                types.error(error)
            }
        }
    }

    fn too_large(&mut self, _: Mismatch, node: NodeId) -> ErrorReported {
        let message = "the type of this code is too large; give parts of it a type of their own, \
                       as in `type Part = { ... }`";
        self.report(Report::new(SpecRule::ARC_20, self.place(node), message))
    }
}
