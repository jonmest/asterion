//! Checks the code of one declaration.

use std::mem;

use asterion_diag::{Diagnostics, ErrorReported, Location, Report, ice};
use asterion_resolve::{
    Body, Expr, ExprId, LocalId, Located, ParamId, PatternId, Primitive, Row, Signature,
    SignatureKind, TypeId, TypeRef,
};
use asterion_span::{Arena, ItemId, NodeId, Symbol, UnorderedMap};
use asterion_spec::SpecRule;

use crate::checked::{Checked, ConstantUse, Creator, Use};
use crate::code::effects::{Limit, Need, Scope};
use crate::code::literals::Number;
use crate::code::operators::Demand;
use crate::context::Context;
use crate::matches::coverage::Choice;
use crate::types::display::Writer;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{self, Ty, TyId, Types};
use crate::types::unify::{Mismatch, Origin, Unifier, Unknown, VariableKind};
use crate::types::written::{self, Source, Written};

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
    pub(crate) found: Found,
    /// What `return` has to return, from the outermost to the innermost function.
    pub(crate) results: Vec<Want>,
    /// Where effects go, from the outermost to the innermost.
    pub(crate) scopes: Vec<Scope>,
    /// Effects that can only be compared once more is known.
    pub(crate) needs: Vec<Need>,
    /// The variables that can be used right now.
    pub(crate) visible: Vec<LocalId>,
    pub(crate) holes: Vec<Hole>,
    /// What types have to support, which is checked once they are known.
    pub(crate) demands: Vec<Demand>,
    pub(crate) numbers: Vec<Number>,
    pub(crate) choices: Vec<Choice>,
}

/// A type that belongs to an expression, besides its own type.
pub(crate) struct TypeAt {
    pub(crate) id: ExprId,
    pub(crate) ty: TyId,
}

/// What was found out so far. The types can still contain variables.
#[derive(Default)]
pub(crate) struct Found {
    expressions: Vec<(ExprId, TyId)>,
    patterns: Vec<(PatternId, TyId)>,
    pub(crate) locals: UnorderedMap<LocalId, TyId>,
    pub(crate) created: UnorderedMap<ExprId, Creator>,
    pub(crate) expected: UnorderedMap<PatternId, Creator>,
    functions: Vec<(ExprId, Use)>,
    pub(crate) arguments: UnorderedMap<ExprId, Box<[usize]>>,
    pub(crate) effects: Vec<TypeAt>,
    pub(crate) caught: Vec<TypeAt>,
    /// Functions, and the types that are expected of them.
    pub(crate) wanted: Vec<TypeAt>,
    /// The effects of the declaration.
    row: Option<TyId>,
}

impl Found {
    /// The type of an expression that was checked recently.
    pub(crate) fn type_of(&self, id: ExprId) -> Option<TyId> {
        let mut latest = self.expressions.iter().rev();
        latest.find(|(other, _)| *other == id).map(|(_, ty)| *ty)
    }
}

/// `?name`
pub(crate) struct Hole {
    pub(crate) name: Option<Symbol>,
    pub(crate) ty: TyId,
    pub(crate) node: NodeId,
    /// The variables that can be used there.
    pub(crate) visible: Vec<LocalId>,
}

/// Checks the code of a function, a constant, or a test.
#[must_use]
pub fn check_body(
    item: ItemId,
    signature: &Signature,
    body: &Body,
    context: &Context<'_>,
) -> (Checked, Diagnostics) {
    let mut checker = Checker {
        context: *context,
        item,
        signature,
        body,
        unifier: Unifier::new(),
        diagnostics: Diagnostics::default(),
        error: None,
        found: Found::default(),
        results: Vec::new(),
        scopes: Vec::new(),
        needs: Vec::new(),
        visible: Vec::new(),
        holes: Vec::new(),
        demands: Vec::new(),
        numbers: Vec::new(),
        choices: Vec::new(),
    };
    checker.declaration();
    let result = checker.finish();
    (result, checker.diagnostics)
}

impl<'program> Checker<'program, '_> {
    fn declaration(&mut self) {
        let signature = self.signature;
        let mut row = self.unifier.types.pure();
        let mut limit = Limit::Constant;
        let want = match &signature.kind {
            SignatureKind::Function(function) => {
                let parameters = self.body.parameters.iter().zip(&function.parameters);
                for (local, parameter) in parameters {
                    let ty = self.own_type(parameter.ty);
                    self.found.locals.insert(*local, ty);
                    self.visible.push(*local);
                }
                row = self.own_row(&function.effects);
                limit = Limit::Signature;
                Want {
                    ty: self.own_type(function.result),
                    because: Because::Result(signature.types[function.result].node),
                }
            }
            SignatureKind::Const(ty) => Want {
                ty: self.own_type(*ty),
                because: Because::Annotation(signature.types[*ty].node),
            },
            SignatureKind::Test | SignatureKind::Type(..) | SignatureKind::Unsupported => {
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

    /// A type in the signature of this declaration. Its problems are reported by
    /// [`check_signature`](crate::check_signature).
    fn own_type(&mut self, ty: TypeId) -> TyId {
        let mut hidden = Diagnostics::default();
        self.convert_and_record(ty, &self.signature.types, &mut hidden)
    }

    /// A type that is written in the code.
    pub(crate) fn annotation(&mut self, ty: TypeId) -> TyId {
        let mut diagnostics = Diagnostics::default();
        mem::swap(&mut diagnostics, &mut self.diagnostics);
        let ty = self.convert_and_record(ty, &self.body.types, &mut diagnostics);
        self.diagnostics = diagnostics;
        ty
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
    fn in_written(
        &mut self,
        types: &Arena<Located<TypeRef>>,
        diagnostics: &mut Diagnostics,
        read: impl FnOnce(&mut Written<'_, '_>, Source<'_>) -> TyId,
    ) -> TyId {
        let written = types;
        let types = &mut self.unifier.types;
        let arguments = own_parameters(self.signature, types);
        let source = Source::new(written, &arguments);
        let mut reader = Written::new(self.context, self.item, types, diagnostics);
        let ty = read(&mut reader, source);
        if let Ty::Error(error) = self.unifier.get(ty) {
            self.error = Some(*error);
        }
        ty
    }

    /// The effects in the signature of this declaration.
    fn own_row(&mut self, row: &Row) -> TyId {
        let mut hidden = Diagnostics::default();
        let types = &self.signature.types;
        self.in_written(types, &mut hidden, |written, source| {
            written.row(row, source, NodeId::ROOT)
        })
    }

    /// Effects that are written in the code.
    pub(crate) fn written_row(&mut self, row: &Row, node: NodeId) -> TyId {
        let mut diagnostics = mem::take(&mut self.diagnostics);
        let types = &self.body.types;
        let row = self.in_written(types, &mut diagnostics, |written, source| {
            written.row(row, source, node)
        });
        self.diagnostics = diagnostics;
        row
    }

    /// New variables for the type parameters of `of`, which is used at `node`.
    pub(crate) fn fresh(&mut self, signature: &Signature, of: Symbol, node: NodeId) -> Box<[TyId]> {
        let variables = signature.generics.iter().enumerate();
        let variables = variables.map(|(position, generic)| {
            let name = generic.name;
            let origin = Origin::Generic { name, of };
            let kind = if written::is_row(signature, ParamId::new(position)) {
                VariableKind::Row
            } else {
                VariableKind::Any
            };
            self.unifier.variable(kind, origin, node)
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

    pub(crate) fn broken(&mut self, node: NodeId, message: &str) -> ErrorReported {
        let error = ice!(self.diagnostics, self.place(node), "{message}");
        self.error = Some(error);
        error
    }

    pub(crate) fn record_expr(&mut self, id: ExprId, ty: TyId) {
        self.found.expressions.push((id, ty));
    }

    pub(crate) fn record_function(&mut self, id: ExprId, used: Use) {
        self.found.functions.push((id, used));
    }

    pub(crate) fn record_pattern(&mut self, id: PatternId, ty: TyId) {
        self.found.patterns.push((id, ty));
    }

    fn finish(&mut self) -> Checked {
        self.settle_effects();
        self.unifier.use_defaults();
        self.report_unknown();
        self.check_demands();
        self.check_numbers();
        self.report_holes();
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

    fn unknown_type(&mut self, unknown: &Unknown) -> ErrorReported {
        let (what, note) = match unknown.origin {
            Origin::Parameter => (
                "the type of this parameter is not known here".to_owned(),
                "write it down, as in `|x: i32| ...`",
            ),
            Origin::Generic { name, of } => (
                format!(
                    "the code does not say what the type `{}` of `{}` is here",
                    self.text(name),
                    self.text(of)
                ),
                "write the whole type down, as in `let x: Option[i32] = ...`",
            ),
            Origin::Literal | Origin::Result | Origin::Element | Origin::Effects | Origin::Hole => {
                (
                    "the type of this is not known here".to_owned(),
                    "write it down, as in `let x: i32 = ...`",
                )
            }
        };
        let place = self.place(unknown.node);
        self.report(Report::new(SpecRule::TYP_41, place, what).note(note))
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
                let name = self.text(self.body.locals[*local].name);
                // A later variable hides an earlier one of the same name.
                if names.contains(&name) {
                    continue;
                }
                if let Some(ty) = self.found.locals.get(local) {
                    report = report.note(format!("`{name}` is `{}`", writer.text(*ty)));
                }
                names.push(name);
            }
            self.diagnostics.warning(report);
        }
    }

    fn collect(&mut self) -> Checked {
        let mut checked = Checked::default();
        let found = mem::take(&mut self.found);
        let mut done = UnorderedMap::default();
        for (id, ty) in found.expressions {
            let node = self.node(id);
            let ty = self.finish_type(ty, &mut checked.types, &mut done, node);
            checked.expressions.insert(id, ty);
        }
        for (id, ty) in found.patterns {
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
        for (id, mut used) in found.functions {
            for argument in &mut used.arguments {
                *argument = self.finish_type(*argument, &mut checked.types, &mut done, used.node);
            }
            checked.functions.insert(id, used.clone());
            checked.uses.push(used);
        }
        for TypeAt { id, ty: row } in found.effects {
            let node = self.node(id);
            let row = self.finish_type(row, &mut checked.types, &mut done, node);
            checked.effects.insert(id, row);
        }
        for TypeAt { id, ty: effect } in found.caught {
            let node = self.node(id);
            let effect = self.finish_type(effect, &mut checked.types, &mut done, node);
            checked.caught.insert(id, effect);
        }
        for TypeAt { id, ty: wanted } in found.wanted {
            let node = self.node(id);
            let wanted = self.finish_type(wanted, &mut checked.types, &mut done, node);
            let found = checked.expressions.get(&id);
            if found.is_some_and(|found| checked.types.is_widened(*found, wanted)) {
                checked.widened.insert(id, wanted);
            }
        }
        if let Some(row) = found.row {
            let row = self.finish_type(row, &mut checked.types, &mut done, NodeId::ROOT);
            checked.row = Some(row);
        }
        for (_, expr) in self.body.expressions.iter() {
            if let Expr::Const(item) = expr.content {
                let node = expr.node;
                checked.constants.push(ConstantUse { item, node });
            }
        }
        checked.created = found.created;
        checked.expected = found.expected;
        checked.arguments = found.arguments;
        checked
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
        let message = "the type of this is too large";
        self.report(Report::new(SpecRule::ARC_20, self.place(node), message))
    }
}

/// The type parameters of a declaration, as seen from its own code.
pub(crate) fn own_parameters(signature: &Signature, types: &mut Types) -> Vec<TyId> {
    let positions = 0..signature.generics.len();
    let parameters = positions.map(|position| {
        let id = ParamId::new(position);
        let parameter = types.add(Ty::Param(id));
        if written::is_row(signature, id) {
            types.add(Ty::Row(ty::Row::sorted(vec![parameter])))
        } else {
            parameter
        }
    });
    parameters.collect()
}
