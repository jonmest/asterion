//! Checks the code of one declaration.

use asterion_diag::{Diagnostics, ErrorReported, Location, Report, ice};
use asterion_resolve::{
    Body, ExprId, LocalId, PatternId, Signature, SignatureKind, TypeId, TypeRef,
};
use asterion_span::{Anchor, Arena, ItemId, NodeId, Symbol, UnorderedMap};
use asterion_spec::SpecRule;

use crate::checked::{Checked, Creator, Use};
use crate::code::literals::Number;
use crate::code::operators::Demand;
use crate::context::Context;
use crate::matches::coverage::Choice;
use crate::types::display::Writer;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId, Types};
use crate::types::unify::{Mismatch, Origin, Unifier, Unknown, VariableKind};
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
    pub(crate) found: Found,
    /// What `return` has to return, from the outermost to the innermost function.
    pub(crate) results: Vec<Want>,
    /// The variables that can be used right now.
    pub(crate) visible: Vec<LocalId>,
    pub(crate) holes: Vec<Hole>,
    /// What types have to support, which is checked once they are known.
    pub(crate) demands: Vec<Demand>,
    pub(crate) numbers: Vec<Number>,
    pub(crate) choices: Vec<Choice>,
}

/// What was found out so far. The types can still contain variables.
#[derive(Default)]
pub(crate) struct Found {
    expressions: Vec<(ExprId, TyId)>,
    patterns: Vec<(PatternId, TyId)>,
    pub(crate) locals: UnorderedMap<LocalId, TyId>,
    pub(crate) created: UnorderedMap<ExprId, Creator>,
    pub(crate) expected: UnorderedMap<PatternId, Creator>,
    pub(crate) functions: Vec<(ExprId, Use)>,
    pub(crate) arguments: UnorderedMap<ExprId, Box<[usize]>>,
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
        let want = match &signature.kind {
            SignatureKind::Function(function) => {
                let parameters = self.body.parameters.iter().zip(&function.parameters);
                for (local, parameter) in parameters {
                    let ty = self.own_type(parameter.ty);
                    self.found.locals.insert(*local, ty);
                    self.visible.push(*local);
                }
                Want {
                    ty: self.own_type(function.result),
                    because: Because::Result(signature.types[function.result].node),
                }
            }
            SignatureKind::Const(ty) => Want {
                ty: self.own_type(*ty),
                because: Because::Annotation(signature.types[*ty].node),
            },
            SignatureKind::Test | SignatureKind::Type(..) | SignatureKind::Unsupported => Want {
                ty: self
                    .unifier
                    .types
                    .primitive(asterion_resolve::Primitive::Unit),
                because: Because::Test,
            },
        };
        self.results.push(want);
        self.expr(self.body.value, Some(want));
    }

    /// A type in the signature of this declaration. Its problems are reported by
    /// [`check_signature`](crate::check_signature).
    fn own_type(&mut self, ty: TypeId) -> TyId {
        let mut hidden = Diagnostics::default();
        let ty = self.convert(ty, &self.signature.types, &mut hidden);
        if let Ty::Error(error) = self.unifier.get(ty) {
            self.error = Some(*error);
        }
        ty
    }

    /// A type that is written in the code.
    pub(crate) fn annotation(&mut self, ty: TypeId) -> TyId {
        let mut diagnostics = Diagnostics::default();
        std::mem::swap(&mut diagnostics, &mut self.diagnostics);
        let ty = self.convert(ty, &self.body.types, &mut diagnostics);
        self.diagnostics = diagnostics;
        if let Ty::Error(error) = self.unifier.get(ty) {
            self.error = Some(*error);
        }
        ty
    }

    fn convert(
        &mut self,
        ty: TypeId,
        written: &Arena<asterion_resolve::Located<TypeRef>>,
        diagnostics: &mut Diagnostics,
    ) -> TyId {
        let types = &mut self.unifier.types;
        let arguments = own_parameters(self.signature, types);
        let source = Source {
            written,
            arguments: &arguments,
        };
        Written::new(self.context, self.item, types, diagnostics).ty(ty, source)
    }

    /// New variables for the type parameters of `of`, which is used at `node`.
    pub(crate) fn fresh(
        &mut self,
        generics: &[asterion_resolve::Generic],
        of: Symbol,
        node: NodeId,
    ) -> Box<[TyId]> {
        let variables = generics.iter().map(|generic| {
            let name = generic.name;
            let origin = Origin::Generic { name, of };
            self.unifier.variable(VariableKind::Any, origin, node)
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
        let item = self.item;
        Location::Node(Anchor { item, node })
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

    pub(crate) fn record_pattern(&mut self, id: PatternId, ty: TyId) {
        self.found.patterns.push((id, ty));
    }

    fn finish(&mut self) -> Checked {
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
            Origin::Literal | Origin::Result | Origin::Hole => (
                "the type of this is not known here".to_owned(),
                "write it down, as in `let x: i32 = ...`",
            ),
        };
        let place = self.place(unknown.node);
        self.report(Report::new(SpecRule::TYP_41, place, what).note(note))
    }

    fn report_holes(&mut self) {
        for hole in std::mem::take(&mut self.holes) {
            let writer = self.writer();
            let name = hole.name.map_or(String::new(), |name| self.text(name));
            let ty = writer.text(hole.ty);
            let message = if self.unifier.is(hole.ty, asterion_resolve::Primitive::Never) {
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
        let found = std::mem::take(&mut self.found);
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
        for (
            id,
            Use {
                item,
                arguments,
                node,
            },
        ) in found.functions
        {
            let arguments = arguments.iter();
            let arguments =
                arguments.map(|ty| self.finish_type(*ty, &mut checked.types, &mut done, node));
            let arguments = arguments.collect();
            let used = Use {
                item,
                arguments,
                node,
            };
            checked.functions.insert(id, used.clone());
            checked.uses.push(used);
        }
        for (_, expr) in self.body.expressions.iter() {
            if let asterion_resolve::Expr::Const(item) = expr.content {
                checked.constants.push((item, expr.node));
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
    let parameters = positions.map(asterion_resolve::ParamId::new);
    parameters.map(|id| types.add(Ty::Param(id))).collect()
}
