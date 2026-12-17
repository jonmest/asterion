//! Reports code that the checker understands, but that cannot become Core yet (PAT-17).
//!
//! This looks at every part of a declaration on its own, so all of them are reported at once. The
//! steps after it only see code that is supported.

use asterion_check::{Ty, TyId, Types};
use asterion_diag::{Diagnostics, Location, Report, ice};
use asterion_resolve::{BinaryOperator, Body, Expr, Primitive, SignatureKind};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::code::lowering::Code;
use crate::project::Project;

/// A part of the language, and the rule that describes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Feature {
    rule: SpecRule,
    /// Its name and a verb, as in "tuples are".
    what: &'static str,
}

const CONSTANTS: Feature = Feature::new(SpecRule::PRG_04, "values outside of functions are");
const FLOATS: Feature = Feature::new(SpecRule::TYP_02, "floating-point numbers are");
const CHARACTERS: Feature = Feature::new(SpecRule::TYP_03, "values of type `Char` are");
const COMPARISONS: Feature =
    Feature::new(SpecRule::TYP_23, "`<` for text and comparisons of `()` are");
const RETURN: Feature = Feature::new(SpecRule::EXP_22, "`return` is");
const HOLES: Feature = Feature::new(SpecRule::TYP_18, "running code with a hole is");
const OTHERS: Feature = Feature::new(SpecRule::EXP_01, "this kind of code is");

impl Feature {
    const fn new(rule: SpecRule, what: &'static str) -> Self {
        Self { rule, what }
    }

    fn report(self, place: Location) -> Report {
        let message = format!("{} not supported yet", self.what);
        Report::new(self.rule, place, message)
    }
}

/// Reports everything in a declaration that is not supported yet.
pub(crate) fn check(code: &Code<'_, '_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    let mut report = |feature: Feature, node| {
        diagnostics.error(feature.report(Location::node(code.item, node)));
    };
    let found = code.project.item(code.item);
    let name = found.map_or(NodeId::ROOT, |item| item.name);
    if let SignatureKind::Const(_) = code.signature.kind {
        report(CONSTANTS, name);
        return diagnostics;
    }
    for (_, expr) in code.body.expressions.iter() {
        if let Some(feature) = unsupported_expr(&expr.content, code) {
            report(feature, expr.node);
        }
    }
    let uses = typed_places(code);
    // A type like this usually appears in many places, so only the first one is reported.
    for feature in [FLOATS, CHARACTERS, OTHERS] {
        let mut uses = uses.iter();
        let first = uses.find(|place| contains(&code.checked.types, place.ty, feature));
        if let Some(place) = first {
            report(feature, place.node);
        }
    }
    diagnostics
}

/// Code that has a type.
struct TypedPlace {
    ty: TyId,
    node: NodeId,
}

fn typed_places(code: &Code<'_, '_>) -> Vec<TypedPlace> {
    let Body {
        expressions,
        patterns,
        locals,
        ..
    } = code.body;
    let checked = code.checked;
    let locals = locals
        .iter()
        .map(|(id, local)| (checked.locals.get(&id), local.node));
    let expressions = expressions
        .iter()
        .map(|(id, expr)| (checked.expressions.get(&id), expr.node));
    let patterns = patterns
        .iter()
        .map(|(id, pattern)| (checked.patterns.get(&id), pattern.node));
    let uses = checked.uses.iter().flat_map(|used| {
        let arguments = used.arguments.iter();
        arguments.map(|ty| (Some(ty), used.node))
    });
    let all = locals.chain(expressions).chain(patterns).chain(uses);
    let typed = all.filter_map(|(ty, node)| Some(TypedPlace { ty: *ty?, node }));
    typed.collect()
}

/// Whether a type, or one inside of it, needs the feature.
fn contains(types: &Types, ty: TyId, feature: Feature) -> bool {
    let ty = types.get(ty);
    unsupported_type(ty) == Some(feature) || ty.parts().any(|part| contains(types, part, feature))
}

/// Says why a trait or implementation cannot become Core: it has types that are not supported yet.
pub(crate) fn outside(
    project: &Project<'_>,
    id: ItemId,
    types: &Types,
    all: &[TyId],
) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    let node = project.item(id).map_or(NodeId::ROOT, |item| item.name);
    let place = Location::node(id, node);
    let mut features = [FLOATS, CHARACTERS, OTHERS].into_iter();
    let found = features.find(|feature| all.iter().any(|ty| contains(types, *ty, *feature)));
    if let Some(feature) = found {
        diagnostics.error(feature.report(place));
    } else {
        let _error = ice!(
            diagnostics,
            place,
            "a trait or implementation is not in Core"
        );
    }
    diagnostics
}

fn unsupported_type(ty: &Ty) -> Option<Feature> {
    match ty {
        Ty::Primitive(primitive) => match primitive {
            Primitive::F32 | Primitive::F64 => Some(FLOATS),
            Primitive::Char => Some(CHARACTERS),
            Primitive::I8
            | Primitive::I16
            | Primitive::I32
            | Primitive::I64
            | Primitive::U8
            | Primitive::U16
            | Primitive::U32
            | Primitive::U64
            | Primitive::Usize
            | Primitive::Bool
            | Primitive::String
            | Primitive::Unit
            | Primitive::Never => None,
        },
        Ty::Named(..)
        | Ty::Tuple(_)
        | Ty::Function(_)
        | Ty::Row(_)
        | Ty::Effect(..)
        | Ty::Param(_) => None,
        Ty::Error(_) | Ty::Variable(_) => Some(OTHERS),
    }
}

/// Looks only at the expression itself, and not at those inside of it.
fn unsupported_expr(expr: &Expr, code: &Code<'_, '_>) -> Option<Feature> {
    match expr {
        Expr::Literal(_)
        | Expr::Local(_)
        | Expr::Function(_)
        | Expr::FunctionOf { .. }
        | Expr::Operation { .. }
        | Expr::Resume
        | Expr::Handle { .. }
        | Expr::Try(_)
        | Expr::Question(_)
        | Expr::Constructor(_)
        | Expr::Closure(_)
        | Expr::Tuple(_)
        | Expr::List { .. }
        | Expr::Element { .. }
        | Expr::Record { .. }
        | Expr::Update { .. }
        | Expr::Field { .. }
        | Expr::Block { .. }
        | Expr::If { .. }
        | Expr::IfLet { .. }
        | Expr::Match { .. }
        | Expr::Call { .. }
        | Expr::MethodCall { .. }
        | Expr::Unary { .. } => None,
        Expr::Binary { operator, left, .. } => unsupported_comparison(*operator, code.ty(*left)?),
        Expr::Const(_) => Some(CONSTANTS),
        Expr::Return(_) => Some(RETURN),
        Expr::Hole(_) => Some(HOLES),
        Expr::Error(_)
        | Expr::Text(_)
        | Expr::Template { .. }
        | Expr::For { .. }
        | Expr::While { .. }
        | Expr::WhileLet { .. }
        | Expr::Break
        | Expr::Continue
        | Expr::Index { .. }
        | Expr::Assign { .. } => Some(OTHERS),
    }
}

fn unsupported_comparison(operator: BinaryOperator, ty: &Ty) -> Option<Feature> {
    let is_equality = matches!(operator, BinaryOperator::Equal | BinaryOperator::NotEqual);
    let is_order = matches!(
        operator,
        BinaryOperator::Less
            | BinaryOperator::LessOrEqual
            | BinaryOperator::Greater
            | BinaryOperator::GreaterOrEqual
    );
    let is_text = matches!(ty, Ty::Primitive(Primitive::String));
    let is_unit = matches!(ty, Ty::Primitive(Primitive::Unit));
    let is_unsupported = is_text && is_order || is_unit && (is_order || is_equality);
    is_unsupported.then_some(COMPARISONS)
}
