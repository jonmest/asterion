//! Reports code that the checker understands, but that cannot become Core yet (PAT-17).
//!
//! This looks at every part of a declaration on its own, so all of them are reported at once. The
//! steps after it only see code that is supported.

use asterion_check::{Ty, TyId};
use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{BinaryOperator, Body, Expr, Primitive, SignatureKind};
use asterion_span::{Anchor, NodeId};
use asterion_spec::SpecRule;

use crate::code::lowering::Code;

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
const COMPARISONS: Feature = Feature::new(
    SpecRule::TYP_23,
    "comparisons of anything but numbers and `Bool` are",
);
const RETURN: Feature = Feature::new(SpecRule::EXP_22, "`return` is");
const EFFECTS: Feature = Feature::new(SpecRule::EFF_04, "running code with effects is");
const HOLES: Feature = Feature::new(SpecRule::TYP_18, "running code with a hole is");
const OTHERS: Feature = Feature::new(SpecRule::EXP_01, "this kind of code is");

impl Feature {
    const fn new(rule: SpecRule, what: &'static str) -> Self {
        Self { rule, what }
    }
}

/// Reports everything in a declaration that is not supported yet.
pub(crate) fn check(code: &Code<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    let mut report = |feature: Feature, node| {
        let item = code.item;
        let place = Location::Node(Anchor { item, node });
        let message = format!("{} not supported yet", feature.what);
        diagnostics.error(Report::new(feature.rule, place, message));
    };
    let found = code.project.item(code.item);
    let name = found.map_or(NodeId::ROOT, |item| item.name);
    if let SignatureKind::Const(_) = code.signature.kind {
        report(CONSTANTS, name);
        return diagnostics;
    }
    if let SignatureKind::Function(function) = &code.signature.kind
        && (!function.effects.effects.is_empty() || function.effects.variable.is_some())
    {
        report(EFFECTS, name);
        return diagnostics;
    }
    for (_, expr) in code.body.expressions.iter() {
        if let Some(feature) = unsupported_expr(&expr.content, code) {
            report(feature, expr.node);
        }
    }
    let uses = typed_places(code);
    // A type like this usually appears in many places, so only the first one is reported.
    for feature in [FLOATS, CHARACTERS, EFFECTS, OTHERS] {
        let mut uses = uses.iter();
        let first = uses.find(|place| contains(code, place.ty, feature));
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

fn typed_places(code: &Code<'_>) -> Vec<TypedPlace> {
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
fn contains(code: &Code<'_>, ty: TyId, feature: Feature) -> bool {
    let ty = code.checked.types.get(ty);
    unsupported_type(ty) == Some(feature) || ty.parts().any(|part| contains(code, part, feature))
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
        Ty::Named(..) | Ty::Tuple(_) | Ty::Function(_) | Ty::Param(_) => None,
        // Every function type has a row, which is usually empty.
        Ty::Row(row) => (!row.effects.is_empty()).then_some(EFFECTS),
        Ty::Effect(..) => Some(EFFECTS),
        Ty::Error(_) | Ty::Variable(_) => Some(OTHERS),
    }
}

/// Looks only at the expression itself, and not at those inside of it.
fn unsupported_expr(expr: &Expr, code: &Code<'_>) -> Option<Feature> {
    match expr {
        Expr::Literal(_)
        | Expr::Local(_)
        | Expr::Function(_)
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
        Expr::Operation { .. } | Expr::Try(_) | Expr::Question(_) => Some(EFFECTS),
        Expr::Hole(_) => Some(HOLES),
        Expr::Error(_)
        | Expr::Text(_)
        | Expr::Template { .. }
        | Expr::TraitFunction { .. }
        | Expr::ParamFunction { .. }
        | Expr::PrimitiveFunction { .. }
        | Expr::Resume
        | Expr::Handle { .. }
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
    let is_comparison = matches!(
        operator,
        BinaryOperator::Equal
            | BinaryOperator::NotEqual
            | BinaryOperator::Less
            | BinaryOperator::LessOrEqual
            | BinaryOperator::Greater
            | BinaryOperator::GreaterOrEqual
    );
    let is_possible = matches!(ty, Ty::Primitive(primitive)
        if !matches!(primitive, Primitive::String | Primitive::Unit));
    (is_comparison && !is_possible).then_some(COMPARISONS)
}
