//! Reports code that the checker understands, but that cannot become Core yet (PAT-17).
//!
//! This looks at every part of a declaration on its own, so all of them are reported at once. The
//! steps after it only see code that is supported.

use asterion_check::Ty;
use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{
    BinaryOperator, Expr, ExprId, Literal, Pattern, Primitive, Signature, SignatureKind,
};
use asterion_span::{Anchor, NodeId, UnorderedSet};
use asterion_spec::SpecRule;

use crate::code::lowering::Code;

/// A part of the language, and the rule that describes it.
#[derive(Debug, Clone, Copy)]
struct Feature {
    rule: SpecRule,
    /// Its name and a verb, as in "tuples are".
    what: &'static str,
}

const GENERICS: Feature = Feature::new(SpecRule::TYP_14, "generic functions are");
const CONSTANTS: Feature = Feature::new(SpecRule::PRG_04, "values outside of functions are");
const FLOATS: Feature = Feature::new(SpecRule::TYP_02, "floating-point numbers are");
const CHARACTERS: Feature = Feature::new(SpecRule::TYP_03, "values of type `Char` are");
const TYPES: Feature = Feature::new(SpecRule::TYP_10, "records and sum types are");
const TUPLES: Feature = Feature::new(SpecRule::TYP_09, "tuples are");
const CLOSURES: Feature = Feature::new(SpecRule::EXP_26, "functions as values are");
const COMPARISONS: Feature = Feature::new(
    SpecRule::TYP_23,
    "comparisons of anything but numbers and `Bool` are",
);
const MATCHES: Feature = Feature::new(SpecRule::EXP_12, "`match` and `if let` are");
const PATTERNS: Feature = Feature::new(SpecRule::EXP_04, "patterns after `let` are");
const METHODS: Feature = Feature::new(SpecRule::EXP_39, "method calls are");
const RETURN: Feature = Feature::new(SpecRule::EXP_22, "`return` is");
const HOLES: Feature = Feature::new(SpecRule::TYP_18, "running code with a hole is");
const OTHERS: Feature = Feature::new(SpecRule::EXP_01, "this kind of code is");

impl Feature {
    const fn new(rule: SpecRule, what: &'static str) -> Self {
        Self { rule, what }
    }
}

/// Reports everything in a declaration that is not supported yet.
pub(crate) fn check(signature: &Signature, code: &Code<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    let mut report = |feature: Feature, node| {
        let item = code.item;
        let place = Location::Node(Anchor { item, node });
        let message = format!("{} not supported yet", feature.what);
        diagnostics.error(Report::new(feature.rule, place, message));
    };
    let found = code.project.item(code.item);
    let name = found.map_or(NodeId::ROOT, |item| item.name);
    if let SignatureKind::Const(_) = signature.kind {
        report(CONSTANTS, name);
        return diagnostics;
    }
    if !signature.generics.is_empty() {
        report(GENERICS, name);
        return diagnostics;
    }
    for parameter in &code.body.parameters {
        if let Some(ty) = code.checked.locals.get(parameter)
            && let Some(feature) = unsupported_type(code.checked.types.get(*ty))
        {
            report(feature, code.body.locals[*parameter].node);
        }
    }
    let called = called_functions(code);
    for (id, expr) in code.body.expressions.iter() {
        if let Some(feature) = unsupported_expr(id, &expr.content, code, &called) {
            report(feature, expr.node);
        }
    }
    for (_, pattern) in code.body.patterns.iter() {
        if !matches!(
            pattern.content,
            Pattern::Wildcard | Pattern::Variable(_, None)
        ) {
            report(PATTERNS, pattern.node);
        }
    }
    diagnostics
}

/// The expressions that are called.
fn called_functions(code: &Code<'_>) -> UnorderedSet<ExprId> {
    let mut called = UnorderedSet::default();
    for (_, expr) in code.body.expressions.iter() {
        if let Expr::Call { function, .. } = expr.content {
            called.insert(function);
        }
    }
    called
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
        Ty::Named(..) => Some(TYPES),
        Ty::Tuple(_) => Some(TUPLES),
        Ty::Function(..) => Some(CLOSURES),
        Ty::Param(_) => Some(GENERICS),
        Ty::Error(_) | Ty::Variable(_) => Some(OTHERS),
    }
}

/// Looks only at the expression itself, and not at those inside of it.
fn unsupported_expr(
    id: ExprId,
    expr: &Expr,
    code: &Code<'_>,
    called: &UnorderedSet<ExprId>,
) -> Option<Feature> {
    match expr {
        Expr::Literal(Literal::Bool(_) | Literal::String(_))
        | Expr::Local(_)
        | Expr::Block { .. }
        | Expr::If { .. }
        | Expr::Call { .. }
        | Expr::Unary { .. } => None,
        // A whole number can also be written where a floating-point number is expected.
        Expr::Literal(_) => unsupported_type(code.ty(id)?),
        Expr::Function(_) => (!called.contains(&id)).then_some(CLOSURES),
        Expr::Closure(_) => Some(CLOSURES),
        Expr::Tuple(parts) => (!parts.is_empty()).then_some(TUPLES),
        Expr::Element { .. } => Some(TUPLES),
        Expr::Binary { operator, left, .. } => unsupported_comparison(*operator, code.ty(*left)?),
        Expr::Constructor(_) | Expr::Record { .. } | Expr::Update { .. } | Expr::Field { .. } => {
            Some(TYPES)
        }
        Expr::Const(_) => Some(CONSTANTS),
        Expr::IfLet { .. } | Expr::Match { .. } => Some(MATCHES),
        Expr::MethodCall { .. } => Some(METHODS),
        Expr::Return(_) => Some(RETURN),
        Expr::Hole(_) => Some(HOLES),
        Expr::Error(_)
        | Expr::Text(_)
        | Expr::Template { .. }
        | Expr::Operation { .. }
        | Expr::TraitFunction { .. }
        | Expr::ParamFunction { .. }
        | Expr::PrimitiveFunction { .. }
        | Expr::Resume
        | Expr::Array(_)
        | Expr::Handle { .. }
        | Expr::For { .. }
        | Expr::While { .. }
        | Expr::WhileLet { .. }
        | Expr::Break
        | Expr::Continue
        | Expr::Index { .. }
        | Expr::Try(_)
        | Expr::Question(_)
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
    let is_text_or_unit = matches!(ty, Ty::Primitive(Primitive::String | Primitive::Unit));
    (is_comparison && is_text_or_unit).then_some(COMPARISONS)
}
