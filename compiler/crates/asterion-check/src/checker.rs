//! Checks the code of one declaration.

use std::mem;

use asterion_diag::{Diagnostics, ErrorReported, Location, Report, ice};
use asterion_resolve::{
    Body, EffectRef, ExprId, LocalId, Located, ParamId, PatternId, Primitive, Signature,
    SignatureKind, TypeId, TypeRef,
};
use asterion_span::{Arena, ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checked::{Checked, ClauseTypes, Unfinished, UnfinishedKind};
use crate::code::closures::{Held, Later, Shares, Sharing};
use crate::code::effects::bounds::Bounded;
use crate::code::effects::operations::Within;
use crate::code::effects::resume::Resume;
use crate::code::effects::scopes::{Allowed, Limit, Need, Performed, Scope};
use crate::code::literals::{Calculation, Number, ZeroDivision};
use crate::code::methods::named_fields::WithoutRecord;
use crate::code::operators::Demand;
use crate::context::Context;
use crate::found::Found;
use crate::matches::coverage::Choice;
use crate::traits::associated::{Waiting, WithoutTrait};
use crate::traits::functions;
use crate::types::display::Writer;
use crate::types::mismatch::{Because, Rounds, Want};
use crate::types::modes;
use crate::types::modes::Parameter;
use crate::types::parameters;
use crate::types::rows::When;
use crate::types::ty::{self, Ty, TyId, Types};
use crate::types::unify::{Origin, Unifier, VariableKind};
use crate::types::written::{Source, Written};

/// The state while the code of one declaration is checked.
pub(crate) struct Checker<'program, 'body> {
    pub(crate) context: Context<'program>,
    pub(crate) item: ItemId,
    pub(crate) signature: &'body Signature,
    pub(crate) body: &'body Body,
    pub(crate) unifier: Unifier,
    pub(crate) diagnostics: Diagnostics,
    /// Proof that this declaration has an error, if it does.
    pub(crate) error: Option<ErrorReported>,
    /// A name that could not be found, in this code or in what it uses. What nothing says because
    /// of that is no mistake of its own.
    pub(crate) failed: Option<ErrorReported>,
    pub(crate) found: Found,
    /// What `return` has to return, from the outermost to the innermost function.
    pub(crate) results: Vec<Want>,
    /// Where effects go, from the outermost to the innermost.
    pub(crate) scopes: Vec<Scope>,
    /// Effects that can only be compared once more is known.
    pub(crate) needs: Vec<Need>,
    /// Effects that cannot fail.
    pub(crate) bounded: Vec<Bounded>,
    /// The effects of deferred code.
    pub(crate) deferred: Vec<Performed>,
    /// Whether `resume` can be called.
    pub(crate) resume: Resume,
    /// The variables that can be used right now.
    pub(crate) visible: Vec<LocalId>,
    pub(crate) holes: Vec<Hole>,
    /// What types have to support, which is checked once they are known.
    pub(crate) demands: Vec<Demand>,
    /// Associated types that depend on types that are still to be found out.
    pub(crate) waiting: Vec<Waiting>,
    /// Where it was already reported that a type does not implement a trait.
    pub(crate) without_trait: Vec<WithoutTrait>,
    pub(crate) numbers: Vec<Number>,
    /// The divisions by the number zero in the code, whose types may not be known yet.
    pub(crate) zero_divisions: Vec<ZeroDivision>,
    /// The calculations with numbers of the code only.
    pub(crate) calculations: Vec<Calculation>,
    pub(crate) choices: Vec<Choice>,
    /// The type parameters of the operations of clauses, which `signature` has after its own.
    pub(crate) clause_types: Vec<ClauseTypes>,
    /// For each `let` whose value is being checked, its pattern if no type is written for it.
    pub(crate) lets: Vec<Option<PatternId>>,
    /// The calls whose closures are being checked, from the outermost to the innermost.
    pub(crate) within: Vec<Within>,
    /// Closures bound by `let` whose bodies wait for the types of their parameters (TYP-41).
    pub(crate) later: Vec<Option<Later>>,
    /// The values before closures with a gap that were not used yet (EXP-11).
    pub(crate) held: Vec<Held>,
    /// The fields such as `.title` of which nothing said to which record they belong (EXP-67).
    pub(crate) without_record: Vec<WithoutRecord>,
    /// Types that code needs before the code after it says what they are.
    pub(crate) rounds: Rounds,
    /// The function that makes the values of the template which is being checked (EXP-29).
    pub(crate) makes_values: Option<ItemId>,
    /// The variables that closures share, if the code has any (EFF-59).
    pub(crate) sharing: Option<Sharing<'body>>,
    pub(crate) shares: Shares,
}

/// `?name`
pub(crate) struct Hole {
    pub(crate) name: Option<Symbol>,
    pub(crate) ty: TyId,
    pub(crate) node: NodeId,
    /// The variables that can be used there.
    pub(crate) visible: Vec<LocalId>,
    /// The effects that code there can have.
    pub(crate) allowed: Allowed,
}

impl<'program> Checker<'program, '_> {
    pub(crate) fn declaration(&mut self) {
        let signature = self.signature;
        // What cannot be found out because of a name that is not there is no mistake of its own.
        self.note_failed(self.body.error().or_else(|| signature.error()));
        let mut row = self.unifier.types.pure();
        let mut limit = Limit::Constant;
        let want = match &signature.kind {
            SignatureKind::Function(function) => {
                let from_trait = modes::from_trait(self.item, self.signature, &self.context);
                let parameters = self.body.parameters.iter().zip(&function.parameters);
                for (position, (local, parameter)) in parameters.enumerate() {
                    let Parameter { ty, is_local } = self.own_parameter(parameter.ty);
                    self.check_beside_type(parameter, ty);
                    self.found.locals.insert(*local, ty);
                    let is_from_trait = from_trait.get(position) == Some(&true)
                        && !modes::is_copied(self.unifier.get(ty));
                    if is_from_trait {
                        self.found.passed.from_trait.push(*local);
                    }
                    if is_local || is_from_trait {
                        self.found.passed.parameters.push(*local);
                    }
                    self.visible.push(*local);
                }
                limit = if function.finds_effects {
                    Limit::Main
                } else {
                    Limit::Signature
                };
                row = self.own_effects(function);
                Want {
                    ty: self.own_type(function.result),
                    because: Because::Result(signature.types[function.result].node),
                }
            }
            SignatureKind::Const(ty) => self.value_outside(*ty),
            SignatureKind::Test
            | SignatureKind::Type(..)
            | SignatureKind::Effect(_)
            | SignatureKind::Trait(_)
            | SignatureKind::TraitName(_)
            | SignatureKind::Impl(_)
            | SignatureKind::EffectName(_)
            | SignatureKind::Unsupported => {
                limit = Limit::Test;
                // A test may fail in any way (MOD-23).
                let kind = VariableKind::Row;
                row = self.unifier.variable(kind, Origin::Effects, NodeId::ROOT);
                Want {
                    ty: self.unifier.types.primitive(Primitive::Unit),
                    because: Because::Test,
                }
            }
        };
        self.results.push(want);
        self.found.row = Some(row);
        self.in_function(row, limit, |checker| {
            checker.expr(checker.body.value, Some(want))
        });
    }

    /// The type of a value outside of functions.
    fn value_outside(&mut self, ty: TypeId) -> Want {
        let node = self.signature.types[ty].node;
        let ty = self.own_type(ty);
        self.check_no_stream_outside(ty, node);
        let because = Because::Annotation(node);
        Want { ty, because }
    }

    /// A type in the signature of this declaration; `check_signature` reports its problems.
    fn own_type(&mut self, ty: TypeId) -> TyId {
        let mut hidden = Diagnostics::default();
        let before = self.found.named.len();
        let found = self.convert_and_record(ty, &self.signature.types, &mut hidden);
        self.found.named.truncate(before);
        self.simplify(found, self.signature.types[ty].node)
    }

    /// The type of a parameter of this declaration.
    fn own_parameter(&mut self, ty: TypeId) -> Parameter {
        let mut hidden = Diagnostics::default();
        let mut is_local = false;
        let before = self.found.named.len();
        let found = self.in_written(&self.signature.types, &mut hidden, |written, source| {
            let parameter = written.parameter(ty, source);
            is_local = parameter.is_local;
            parameter.ty
        });
        self.found.named.truncate(before);
        let ty = self.simplify(found, self.signature.types[ty].node);
        Parameter { ty, is_local }
    }

    /// A type that is written in the code.
    pub(crate) fn annotation(&mut self, ty: TypeId) -> TyId {
        let mut diagnostics = Diagnostics::default();
        mem::swap(&mut diagnostics, &mut self.diagnostics);
        let found = self.convert_and_record(ty, &self.body.types, &mut diagnostics);
        self.diagnostics = diagnostics;
        // `Self.Item` can be a type that another implementation chooses (TYP-34).
        self.simplify(found, self.body.types[ty].node)
    }

    /// The type that is written for a parameter of a closure.
    pub(crate) fn parameter_annotation(&mut self, ty: TypeId) -> Parameter {
        let mut diagnostics = mem::take(&mut self.diagnostics);
        let mut is_local = false;
        let found = self.in_written(&self.body.types, &mut diagnostics, |written, source| {
            let parameter = written.parameter(ty, source);
            is_local = parameter.is_local;
            parameter.ty
        });
        self.diagnostics = diagnostics;
        let ty = self.simplify(found, self.body.types[ty].node);
        Parameter { ty, is_local }
    }

    fn convert_and_record(
        &mut self,
        ty: TypeId,
        written: &Arena<Located<TypeRef>>,
        diagnostics: &mut Diagnostics,
    ) -> TyId {
        self.in_written(written, diagnostics, |written, source| {
            written.ty(ty, source)
        })
    }

    /// Reads something in this declaration, where its type parameters stand for themselves.
    pub(crate) fn in_written(
        &mut self,
        types: &Arena<Located<TypeRef>>,
        diagnostics: &mut Diagnostics,
        read: impl FnOnce(&mut Written<'_, '_>, Source<'_>) -> TyId,
    ) -> TyId {
        let written = types;
        let types = &mut self.unifier.types;
        let arguments = own_parameters(self.item, self.signature, &self.context, types);
        let source = Source {
            written,
            ..Source::new(self.signature, &arguments)
        };
        let mut reader = Written::new(self.context, self.item, types, diagnostics);
        let ty = read(&mut reader, source);
        self.found.named.append(&mut reader.with_bounds);
        if let Ty::Error(error) = self.unifier.get(ty) {
            self.error = Some(*error);
        }
        ty
    }

    /// An effect in front of a clause.
    pub(crate) fn written_effect(&mut self, effect: &EffectRef) -> TyId {
        let effect_node = effect.node;
        let mut diagnostics = mem::take(&mut self.diagnostics);
        let types = &self.body.types;
        let effect = self.in_written(types, &mut diagnostics, |written, source| {
            written.effect(effect, source)
        });
        self.diagnostics = diagnostics;
        self.simplify(effect, effect_node)
    }

    /// New variables for the type parameters of `of`, which is used at `node`.
    pub(crate) fn fresh(&mut self, signature: &Signature, of: Symbol, node: NodeId) -> Box<[TyId]> {
        let variables = signature.generics.iter().enumerate();
        let variables = variables.map(|(position, generic)| {
            let name = generic.name;
            let origin =
                parameters::origin(signature, ParamId::new(position), name, of, &self.context);
            let kind = if parameters::is_row_in(signature, ParamId::new(position), &self.context) {
                VariableKind::Row
            } else {
                VariableKind::Any
            };
            let ty = self.unifier.variable(kind, origin, node);
            if self.context.cannot_fail(generic) {
                self.bounded.push(Bounded {
                    row: ty,
                    parameter: name,
                    function: of,
                    node,
                });
            }
            ty
        });
        variables.collect()
    }

    pub(crate) fn writer(&self) -> Writer<'program, '_, Unifier> {
        Writer {
            context: self.context,
            generics: &self.signature.generics,
            types: &self.unifier,
        }
    }

    pub(crate) fn text(&self, symbol: Symbol) -> String {
        self.context.text(symbol)
    }

    pub(crate) fn place(&self, node: NodeId) -> Location {
        Location::node(self.item, node)
    }

    pub(crate) fn node(&self, id: ExprId) -> NodeId {
        self.body.expressions[id].node
    }

    /// Notes a name that could not be found, in this code or in what it uses.
    pub(crate) fn note_failed(&mut self, failed: Option<ErrorReported>) {
        self.failed = self.failed.or(failed);
        self.error = self.error.or(failed);
    }

    pub(crate) fn report(&mut self, report: Report) -> ErrorReported {
        let error = self.diagnostics.error(report);
        self.error = Some(error);
        error
    }

    /// Reports an error, and returns the type that stands for it.
    pub(crate) fn fail(
        &mut self,
        rule: SpecRule,
        node: NodeId,
        message: impl Into<String>,
    ) -> TyId {
        let error = self.report(Report::new(rule, self.place(node), message));
        self.poison(error)
    }

    pub(crate) fn poison(&mut self, error: ErrorReported) -> TyId {
        self.error = Some(error);
        self.unifier.types.error(error)
    }

    /// A type in the place of one that a bug in the compiler made impossible to find.
    pub(crate) fn fail_broken(&mut self, node: NodeId, message: &str) -> TyId {
        let error = self.broken(node, message);
        self.poison(error)
    }

    pub(crate) fn broken(&mut self, node: NodeId, message: &str) -> ErrorReported {
        let error = ice!(self.diagnostics, self.place(node), "{message}");
        self.error = Some(error);
        error
    }

    /// Decides the types that the code leaves open.
    pub(crate) fn decide(&mut self) {
        self.settle_associated_types();
        self.settle_effects(When::Early);
        // A number decides its type before the other checks, because an associated type of that
        // type can have effects, which they have to see.
        self.unifier.use_number_defaults();
        self.settle_associated_types();
        self.settle_effects(When::Last);
        self.check_open_calls();
        self.check_effects_of_test();
        self.check_effects_of_main();
        self.check_deferred();
        self.check_bounds();
        self.unifier.use_defaults();
        self.settle_associated_types();
    }

    /// Reports what is left to report, and returns what was found out.
    pub(crate) fn finish(&mut self) -> Checked {
        self.report_missing_from_signature();
        self.report_fields_without_record();
        self.report_unknown();
        self.check_demands();
        self.check_numbers();
        self.check_zero_divisions();
        self.check_calculations();
        self.report_holes();
        self.warn_about_stopping();
        self.warn_about_nested();
        self.check_evidence();
        self.note_placed_calls();
        self.warn_about_unfinished();
        self.check_tasks();
        self.check_modes();
        self.unifier.is_checked = true;
        let mut checked = self.collect();
        self.check_choices(&mut checked);
        checked
    }

    /// Reports types that could not be found out (TYP-41).
    fn report_unknown(&mut self) {
        let unknown: Vec<_> = self.unifier.unknown().collect();
        let Some(first) = unknown.first() else {
            return;
        };
        // After an error, it would have been known if the code was right.
        if let Some(error) = self.error {
            self.unifier.give_up(error);
            return;
        }
        let mut error = None;
        let mut reported = Vec::new();
        for unknown in &unknown {
            if !reported.contains(&unknown.node) {
                reported.push(unknown.node);
                error = Some(self.unknown_type(unknown));
            }
        }
        let error = error.unwrap_or_else(|| self.broken(first.node, "an unknown type is lost"));
        self.unifier.give_up(error);
    }

    /// Notes `?name`, whose type is what the code around it wants.
    pub(crate) fn hole(&mut self, name: Option<Symbol>, node: NodeId, want: Option<Want>) -> TyId {
        let ty = match want {
            Some(want) => want.ty,
            None => self.unifier.variable(VariableKind::Any, Origin::Hole, node),
        };
        let visible = self.visible.clone();
        let allowed = self.allowed_here();
        self.holes.push(Hole {
            name,
            ty,
            node,
            visible,
            allowed,
        });
        ty
    }

    fn report_holes(&mut self) {
        for hole in mem::take(&mut self.holes) {
            let writer = self.writer();
            let name = hole.name.map_or(String::new(), |name| self.text(name));
            let ty = writer.text(hole.ty);
            let message = if self.unifier.is(hole.ty, Primitive::Never) {
                format!("`?{name}` still has to be written")
            } else {
                format!("`?{name}` still has to be written, and should be `{ty}`")
            };
            let mut report = Report::new(SpecRule::TYP_18, self.place(hole.node), message);
            let mut names = Vec::new();
            for local in hole.visible.iter().rev() {
                let Some(name) = self.written_name(*local) else {
                    continue;
                };
                let name = self.text(name);
                // A later variable hides an earlier one of the same name.
                if names.contains(&name) {
                    continue;
                }
                if let Some(ty) = self.found.locals.get(local) {
                    report = report.note(format!("`{name}` is `{}`", writer.text(*ty)));
                }
                names.push(name);
            }
            if let Some(effects) = self.allowed_text(&hole.allowed) {
                report = report.note(effects);
            }
            self.diagnostics.warning(report);
            self.found.unfinished.push(Unfinished {
                kind: UnfinishedKind::Hole(hole.name),
                node: hole.node,
            });
        }
    }
}

/// The type parameters of a declaration, as seen from its own code.
pub(crate) fn own_parameters(
    item: ItemId,
    signature: &Signature,
    context: &Context<'_>,
    types: &mut Types,
) -> Vec<TyId> {
    let positions = 0..signature.generics.len();
    let parameters = positions.map(|position| {
        let id = ParamId::new(position);
        let parameter = types.add(Ty::Param(id));
        if functions::is_row(item, signature, id, context) {
            types.add(Ty::Row(ty::Row::sorted(vec![parameter])))
        } else {
            parameter
        }
    });
    parameters.collect()
}
